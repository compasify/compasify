import { Link, router } from '@inertiajs/react';
import { LoaderCircle, Plus, Users, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { Project, ProjectTeamsResponse, TeamSummaryDto } from '@/types/org';
import { getInitials } from '@/lib/utils';

function LinkTeamsIllustration() {
    return (
        <div
            aria-hidden="true"
            className="relative flex h-32 w-full items-center justify-center overflow-hidden rounded-t-xl bg-gradient-to-b from-[#F1F2F4] to-[#E6E8EC] dark:from-[#282E33] dark:to-[#1D2125]"
        >
            <svg viewBox="0 0 420 132" className="h-full w-full max-w-[380px]" fill="none">
                {/* Sparkles */}
                <path
                    d="M312 18l2.5 5.5 5.5 2.5-5.5 2.5-2.5 5.5-2.5-5.5-5.5-2.5 5.5-2.5 2.5-5.5Z"
                    fill="#626F86"
                    opacity="0.65"
                />
                <path
                    d="M332 38l1.6 3.6 3.6 1.6-3.6 1.6-1.6 3.6-1.6-3.6-3.6-1.6 3.6-1.6 1.6-3.6Z"
                    fill="#626F86"
                    opacity="0.5"
                />
                <path
                    d="M342 18l1.3 2.8 2.8 1.3-2.8 1.3-1.3 2.8-1.3-2.8-2.8-1.3 2.8-1.3 1.3-2.8Z"
                    fill="#626F86"
                    opacity="0.45"
                />
                <path
                    d="M98 30c-10 4-16 14-14 25"
                    stroke="#B3B9C4"
                    strokeWidth="1.5"
                    strokeDasharray="3 3"
                    strokeLinecap="round"
                />

                {/* Bottom 3 mini space cards */}
                <g transform="translate(56 84) rotate(-2)">
                    <rect width="84" height="44" rx="8" fill="#FFFFFF" stroke="#DFE1E6" />
                    <rect x="10" y="12" width="18" height="18" rx="4" fill="#0C66E4" />
                    <path
                        d="M15 21l3 3 5-6"
                        stroke="#FFFFFF"
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                    <rect x="35" y="15" width="36" height="4.5" rx="2.25" fill="#DFE1E6" />
                    <rect x="35" y="23" width="24" height="3.5" rx="1.75" fill="#EBECF0" />
                </g>

                <g transform="translate(154 78) rotate(-4)">
                    <rect width="92" height="46" rx="8" fill="#FFFFFF" stroke="#DFE1E6" />
                    <rect x="10" y="12" width="18" height="18" rx="4" fill="#2684FF" />
                    <rect x="14" y="16" width="10" height="3" rx="1" fill="#FFFFFF" />
                    <rect x="14" y="21" width="7" height="3" rx="1" fill="#B3D4FF" />
                    <rect x="35" y="15" width="42" height="4.5" rx="2.25" fill="#DFE1E6" />
                    <rect x="35" y="23" width="28" height="3.5" rx="1.75" fill="#EBECF0" />
                </g>

                <g transform="translate(260 72) rotate(-5)">
                    <rect width="88" height="46" rx="8" fill="#FFFFFF" stroke="#DFE1E6" />
                    <rect x="10" y="12" width="18" height="18" rx="4" fill="#0C66E4" />
                    <circle cx="19" cy="21" r="4" stroke="#FFFFFF" strokeWidth="1.6" />
                    <rect x="35" y="15" width="38" height="4.5" rx="2.25" fill="#DFE1E6" />
                    <rect x="35" y="23" width="24" height="3.5" rx="1.75" fill="#EBECF0" />
                </g>

                {/* Main floating Team Awesome pill */}
                <g transform="translate(88 28) rotate(-4)">
                    <rect width="224" height="46" rx="10" fill="#FFFFFF" stroke="#DFE1E6" />
                    <rect x="10" y="9" width="28" height="28" rx="7" fill="#A3E635" />
                    <circle cx="21" cy="20.5" r="3" stroke="#172B4D" strokeWidth="1.6" />
                    <path
                        d="M16.5 28c.8-2.3 2.5-3.4 4.5-3.4s3.7 1.1 4.5 3.4"
                        stroke="#172B4D"
                        strokeWidth="1.6"
                        strokeLinecap="round"
                    />
                    <circle cx="28" cy="21.5" r="2.2" stroke="#172B4D" strokeWidth="1.4" />
                    <rect x="46" y="18" width="64" height="6" rx="3" fill="#44546F" />
                    <rect x="46" y="27" width="40" height="4" rx="2" fill="#C1C7D0" />
                    {/* Overlapping colorful team member avatars */}
                    <g transform="translate(132 10)">
                        <circle cx="13" cy="13" r="12" fill="#8B5CF6" stroke="#FFFFFF" strokeWidth="2" />
                        <circle cx="13" cy="10.5" r="3.4" fill="#FDE68A" />
                        <path d="M7.5 20.5c1.1-3.1 3.1-4.5 5.5-4.5s4.4 1.4 5.5 4.5" fill="#312E81" />

                        <circle cx="31" cy="13" r="12" fill="#0EA5E9" stroke="#FFFFFF" strokeWidth="2" />
                        <circle cx="31" cy="10.5" r="3.4" fill="#FED7AA" />
                        <path d="M25.5 20.5c1.1-3.1 3.1-4.5 5.5-4.5s4.4 1.4 5.5 4.5" fill="#1E3A8A" />

                        <circle cx="49" cy="13" r="12" fill="#10B981" stroke="#FFFFFF" strokeWidth="2" />
                        <circle cx="49" cy="10.5" r="3.4" fill="#FDBA74" />
                        <path d="M43.5 20.5c1.1-3.1 3.1-4.5 5.5-4.5s4.4 1.4 5.5 4.5" fill="#064E3B" />

                        <circle cx="67" cy="13" r="12" fill="#F59E0B" stroke="#FFFFFF" strokeWidth="2" />
                        <circle cx="67" cy="10.5" r="3.4" fill="#FEF3C7" />
                        <path d="M61.5 20.5c1.1-3.1 3.1-4.5 5.5-4.5s4.4 1.4 5.5 4.5" fill="#78350F" />
                    </g>
                </g>
            </svg>
        </div>
    );
}

export function LinkTeamsDialog({
    project,
    canAdminister,
    open,
    onOpenChange,
}: {
    project: Project;
    canAdminister: boolean;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();
    const base = `/projects/${project.id}`;
    const [teamsData, setTeamsData] = useState<ProjectTeamsResponse | null>(null);
    const [loading, setLoading] = useState(false);
    const [saving, setSaving] = useState(false);
    const [stagedIds, setStagedIds] = useState<number[]>([]);
    const [query, setQuery] = useState('');
    const [dropdownOpen, setDropdownOpen] = useState(false);
    const inputRef = useRef<HTMLInputElement>(null);

    const loadTeams = useCallback(async () => {
        setLoading(true);
        try {
            const res = await fetch(`${base}/teams`, {
                credentials: 'same-origin',
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                const data = (await res.json()) as ProjectTeamsResponse;
                setTeamsData(data);
                setStagedIds(data.contributingTeams.map((team) => team.id));
            }
        } finally {
            setLoading(false);
        }
    }, [base]);

    useEffect(() => {
        if (open) {
            setQuery('');
            setDropdownOpen(false);
            void loadTeams();
        }
    }, [open, loadTeams]);

    const allTeams = useMemo<TeamSummaryDto[]>(() => {
        if (!teamsData) return [];
        const map = new Map<number, TeamSummaryDto>();
        for (const team of teamsData.contributingTeams) map.set(team.id, team);
        for (const team of teamsData.availableTeams) map.set(team.id, team);
        return Array.from(map.values());
    }, [teamsData]);

    const teamById = useMemo(() => new Map(allTeams.map((team) => [team.id, team])), [allTeams]);

    const stagedTeams = useMemo(
        () => stagedIds.map((id) => teamById.get(id)).filter((team): team is TeamSummaryDto => Boolean(team)),
        [stagedIds, teamById],
    );

    const candidateTeams = useMemo(() => {
        const selectedSet = new Set(stagedIds);
        const q = query.trim().toLowerCase();
        return allTeams.filter((team) => {
            if (selectedSet.has(team.id)) return false;
            if (!q) return true;
            return team.name.toLowerCase().includes(q) || team.handle.toLowerCase().includes(q);
        });
    }, [allTeams, stagedIds, query]);

    const initialIds = useMemo(() => new Set((teamsData?.contributingTeams ?? []).map((team) => team.id)), [teamsData]);

    const hasChanges = useMemo(() => {
        if (!teamsData) return false;
        if (stagedIds.length !== initialIds.size) return true;
        return stagedIds.some((id) => !initialIds.has(id));
    }, [teamsData, stagedIds, initialIds]);

    const addTeam = (id: number) => {
        setStagedIds((prev) => (prev.includes(id) ? prev : [...prev, id]));
        setQuery('');
        inputRef.current?.focus();
    };

    const removeTeam = (id: number) => {
        setStagedIds((prev) => prev.filter((item) => item !== id));
    };

    const handleSave = async () => {
        if (!teamsData || saving) return;
        if (!hasChanges) {
            onOpenChange(false);
            return;
        }
        const nextSet = new Set(stagedIds);
        const toAdd = stagedIds.filter((id) => !initialIds.has(id));
        const toRemove = Array.from(initialIds).filter((id) => !nextSet.has(id));

        setSaving(true);
        try {
            for (const teamId of toAdd) {
                const res = await fetch(`${base}/teams`, {
                    method: 'POST',
                    credentials: 'same-origin',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({ team_id: teamId }),
                });
                if (!res.ok) {
                    toast.error(t('errors.serverErrorTitle'));
                    return;
                }
            }
            for (const teamId of toRemove) {
                const res = await fetch(`${base}/teams/${teamId}`, {
                    method: 'DELETE',
                    credentials: 'same-origin',
                    headers: buildJsonHeaders(),
                });
                if (!res.ok) {
                    toast.error(t('errors.serverErrorTitle'));
                    return;
                }
            }
            toast.success(t('projects.header.teamsSaved'));
            onOpenChange(false);
            router.reload();
        } finally {
            setSaving(false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-[440px] overflow-visible p-0" data-testid="project-link-teams-dialog">
                <LinkTeamsIllustration />

                <div className="space-y-4 px-6 pt-5 pb-6">
                    <DialogHeader className="pb-0">
                        <DialogTitle className="text-lg font-semibold text-[var(--text-primary)]">
                            {t('projects.header.contributingTeams')}
                        </DialogTitle>
                        <DialogDescription className="text-[13px] leading-relaxed text-[var(--text-secondary)]">
                            {t('projects.header.contributingTeamsDesc', { project: project.name })}
                        </DialogDescription>
                    </DialogHeader>

                    {loading && !teamsData ? (
                        <div className="flex items-center gap-2 py-4 text-xs text-[var(--text-muted)]">
                            <LoaderCircle className="size-4 animate-spin" />
                            <span>{t('common.loading')}</span>
                        </div>
                    ) : (
                        <div className="space-y-3">
                            {/* Search & add teams input (Jira style) */}
                            {canAdminister && (
                                <div className="relative">
                                    <div
                                        onClick={() => {
                                            setDropdownOpen(true);
                                            inputRef.current?.focus();
                                        }}
                                        className="flex min-h-10 flex-wrap items-center gap-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2.5 py-1.5 transition-colors focus-within:border-[var(--focus-ring)] focus-within:ring-1 focus-within:ring-[var(--focus-ring)]"
                                    >
                                        <Users className="size-4 shrink-0 text-[var(--text-muted)]" />
                                        {stagedTeams.map((team) => (
                                            <span
                                                key={team.id}
                                                className="inline-flex items-center gap-1 rounded bg-[var(--bg-subtle)] py-0.5 pr-1 pl-2 text-xs font-medium text-[var(--text-primary)]"
                                            >
                                                <span
                                                    className="size-2 shrink-0 rounded-full"
                                                    style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                                />
                                                <span className="max-w-[130px] truncate">{team.name}</span>
                                                <button
                                                    type="button"
                                                    onClick={(e) => {
                                                        e.stopPropagation();
                                                        removeTeam(team.id);
                                                    }}
                                                    aria-label={`${t('projects.header.unlinkTeam')}: ${team.name}`}
                                                    data-testid={`project-unlink-team-${team.id}`}
                                                    className="inline-flex size-4 cursor-pointer items-center justify-center rounded-sm text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                                >
                                                    <X className="size-3" />
                                                </button>
                                            </span>
                                        ))}
                                        <input
                                            ref={inputRef}
                                            type="text"
                                            value={query}
                                            onFocus={() => setDropdownOpen(true)}
                                            onBlur={() => setTimeout(() => setDropdownOpen(false), 150)}
                                            onChange={(e) => {
                                                setQuery(e.target.value);
                                                setDropdownOpen(true);
                                            }}
                                            placeholder={
                                                stagedTeams.length === 0 ? t('projects.header.searchAndAddTeams') : ''
                                            }
                                            data-testid="project-teams-search-input"
                                            className="min-w-[120px] flex-1 bg-transparent text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] outline-none"
                                        />
                                    </div>

                                    {dropdownOpen && (
                                        <div className="absolute right-0 left-0 z-30 mt-1 max-h-48 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-[var(--shadow-md)]">
                                            {allTeams.length === 0 ? (
                                                <div className="space-y-2 px-3 py-3 text-center">
                                                    <p className="text-xs text-[var(--text-muted)]">
                                                        {t('projects.header.noOrgTeamsYet')}
                                                    </p>
                                                    <Link
                                                        href="/teams"
                                                        onClick={() => onOpenChange(false)}
                                                        className="inline-flex items-center gap-1 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        <Plus className="size-3.5" />
                                                        {t('projects.header.createTeamLink')}
                                                    </Link>
                                                </div>
                                            ) : candidateTeams.length === 0 ? (
                                                <p className="px-3 py-2 text-xs text-[var(--text-muted)]">
                                                    {query.trim()
                                                        ? t('projects.header.noMatchingTeams')
                                                        : t('projects.header.allTeamsLinked')}
                                                </p>
                                            ) : (
                                                candidateTeams.map((team) => (
                                                    <button
                                                        key={team.id}
                                                        type="button"
                                                        onMouseDown={(e) => e.preventDefault()}
                                                        onClick={() => addTeam(team.id)}
                                                        data-testid={`project-link-team-${team.id}`}
                                                        className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-2.5 py-2 text-left text-[13px] transition-colors hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <span className="flex min-w-0 items-center gap-2">
                                                            <span
                                                                className="inline-flex size-6 shrink-0 items-center justify-center rounded-md text-[10px] font-bold text-white"
                                                                style={{
                                                                    backgroundColor: team.avatar_color || '#0C66E4',
                                                                }}
                                                            >
                                                                {getInitials(team.name)}
                                                            </span>
                                                            <span className="min-w-0">
                                                                <span className="block truncate font-medium text-[var(--text-primary)]">
                                                                    {team.name}
                                                                </span>
                                                                <span className="block truncate font-mono text-[11px] text-[var(--text-muted)]">
                                                                    @{team.handle}
                                                                </span>
                                                            </span>
                                                        </span>
                                                        <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                                                            {t('projects.header.teamMembersCount', {
                                                                count: team.member_count,
                                                            })}
                                                        </span>
                                                    </button>
                                                ))
                                            )}
                                        </div>
                                    )}
                                </div>
                            )}

                            {/* Read-only list when user cannot administer */}
                            {!canAdminister && (
                                <div className="space-y-1.5">
                                    {stagedTeams.length === 0 ? (
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('projects.header.noTeamsLinked')}
                                        </p>
                                    ) : (
                                        stagedTeams.map((team) => (
                                            <Link
                                                key={team.id}
                                                href={`/teams/${team.id}`}
                                                onClick={() => onOpenChange(false)}
                                                className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-[13px] hover:bg-[var(--bg-hover)]"
                                            >
                                                <span className="flex min-w-0 items-center gap-2">
                                                    <span
                                                        className="size-2.5 shrink-0 rounded-full"
                                                        style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                                    />
                                                    <span className="truncate font-medium">{team.name}</span>
                                                </span>
                                                <span className="text-xs text-[var(--text-muted)]">
                                                    {t('projects.header.teamMembersCount', {
                                                        count: team.member_count,
                                                    })}
                                                </span>
                                            </Link>
                                        ))
                                    )}
                                </div>
                            )}

                            {/* Quick helper link when no teams exist in workspace */}
                            {canAdminister && !dropdownOpen && teamsData && allTeams.length === 0 && (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.header.noOrgTeamsYet')}{' '}
                                    <Link
                                        href="/teams"
                                        onClick={() => onOpenChange(false)}
                                        className="font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        {t('projects.header.createTeamLink')}
                                    </Link>
                                </p>
                            )}
                        </div>
                    )}

                    <div className="flex items-center justify-end gap-2 pt-2">
                        <Button type="button" variant="ghost" disabled={saving} onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        {canAdminister && (
                            <Button
                                type="button"
                                disabled={saving || loading}
                                onClick={() => void handleSave()}
                                data-testid="project-link-teams-save-btn"
                            >
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        )}
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}
