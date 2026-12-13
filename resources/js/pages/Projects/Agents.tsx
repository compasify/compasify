import { Head, Link, router } from '@inertiajs/react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { Project } from '@/types/org';

interface Agent {
    account: { id: number; user_id: number; sponsor_id: number | null; skills: string[]; revoked_at: string | null };
    name: string;
    sponsor: string | null;
    scopes: string[] | null;
    expires_at: string | null;
}

interface Props {
    project: Project;
    agents: Agent[];
    roles: { id: number; name: string }[];
    scopes: string[];
    agentRunConsole?: boolean;
}

export default function ProjectAgents({ project, agents, roles, scopes, agentRunConsole }: Props) {
    const { t } = useTranslation();
    const [name, setName] = useState('');
    const [role, setRole] = useState('');
    const [skills, setSkills] = useState('');
    const [days, setDays] = useState('30');
    const [selected, setSelected] = useState<string[]>([]);
    const [token, setToken] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const path = `/projects/${project.id}/agents`;

    async function submit(agent?: Agent) {
        if (busy || (agent && !window.confirm(t('projects.agents.confirm', { name: agent.name })))) return;
        setBusy(true);
        setError('');
        try {
            const response = await fetch(agent ? `${path}/${agent.account.id}` : path, {
                method: agent ? 'DELETE' : 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: agent
                    ? undefined
                    : JSON.stringify({
                          name,
                          project_role_id: Number(role),
                          expires_in_days: Number(days),
                          scopes: selected,
                          skills: skills
                              .split(',')
                              .map((s) => s.trim())
                              .filter(Boolean),
                      }),
            });
            if (response.status !== (agent ? 204 : 201)) {
                const data = await response.json().catch(() => null);
                setError(data?.message || t('projects.agents.error'));
                return;
            }
            if (!agent) {
                const data = await response.json();
                setToken(data.plaintext_token);
                setName('');
                setSkills('');
                setSelected([]);
                setRole('');
            }
            router.reload({ only: ['agents'] });
        } catch {
            setError(t('projects.agents.error'));
        } finally {
            setBusy(false);
        }
    }

    return (
        <ProjectLayout project={project}>
            <Head title={t('projects.agents.title')} />
            <section className="mx-auto max-w-4xl space-y-5 p-6">
                <h1 className="text-xl font-semibold">{t('projects.agents.title')}</h1>
                <p>{t('projects.agents.description')}</p>
                {agentRunConsole && (
                    <Button variant="outline" asChild>
                        <Link href={`/projects/${project.id}/agent-runs`}>{t('agentConsole.title')}</Link>
                    </Button>
                )}
                {error && (
                    <p role="alert" className="text-destructive">
                        {error}
                    </p>
                )}
                {token ? (
                    <div role="status" className="space-y-2 rounded border p-4">
                        <label htmlFor="agent-token">{t('projects.agents.secret')}</label>
                        <Input
                            id="agent-token"
                            readOnly
                            autoComplete="off"
                            value={token}
                            onFocus={(e) => e.target.select()}
                        />
                        <Button onClick={() => setToken('')}>{t('common.close')}</Button>
                    </div>
                ) : (
                    !project.archived_at && (
                        <fieldset disabled={busy} className="grid gap-4 rounded border p-4 sm:grid-cols-2">
                            <label>
                                {t('common.name')}
                                <Input maxLength={80} value={name} onChange={(e) => setName(e.target.value)} />
                            </label>
                            <label>
                                {t('projects.agents.role')}
                                <select
                                    className="bg-background block h-9 w-full rounded border"
                                    value={role}
                                    onChange={(e) => setRole(e.target.value)}
                                >
                                    <option value="">{t('common.selectPlaceholder')}</option>
                                    {roles.map((r) => (
                                        <option key={r.id} value={r.id}>
                                            {r.name}
                                        </option>
                                    ))}
                                </select>
                            </label>
                            <label>
                                {t('projects.agents.skills')}
                                <Input value={skills} onChange={(e) => setSkills(e.target.value)} />
                            </label>
                            <label>
                                {t('projects.agents.days')}
                                <Input
                                    type="number"
                                    min={1}
                                    max={90}
                                    value={days}
                                    onChange={(e) => setDays(e.target.value)}
                                />
                            </label>
                            <fieldset className="flex flex-wrap gap-3 sm:col-span-2">
                                <legend className="mb-1">{t('projects.agents.scopes')}</legend>
                                {scopes.map((scope) => (
                                    <label className="flex items-center gap-1" key={scope}>
                                        <input
                                            type="checkbox"
                                            checked={selected.includes(scope)}
                                            onChange={(e) =>
                                                setSelected(
                                                    e.target.checked
                                                        ? [...selected, scope]
                                                        : selected.filter((s) => s !== scope),
                                                )
                                            }
                                        />
                                        {scope}
                                    </label>
                                ))}
                            </fieldset>
                            <Button
                                disabled={
                                    !name.trim() ||
                                    !role ||
                                    !selected.length ||
                                    !Number.isInteger(Number(days)) ||
                                    Number(days) < 1 ||
                                    Number(days) > 90
                                }
                                onClick={() => submit()}
                            >
                                {t('common.create')}
                            </Button>
                        </fieldset>
                    )
                )}
                {agents.map((agent) => (
                    <article key={agent.account.id} className="space-y-2 rounded border p-4">
                        <h2 className="font-medium">
                            {agent.name} · #{agent.account.user_id}
                        </h2>
                        <p>
                            {t('projects.agents.sponsor')}: {agent.sponsor ?? '—'} · {agent.account.skills.join(', ')}
                        </p>
                        <p className="text-muted-foreground text-sm">
                            {agent.scopes?.join(' · ')} {agent.expires_at}
                        </p>
                        {agent.account.revoked_at ? (
                            <p>{t('projects.agents.revoked')}</p>
                        ) : (
                            <Button
                                size="sm"
                                variant="outline"
                                disabled={busy || !!token}
                                onClick={() => submit(agent)}
                            >
                                {t('projects.agents.revoke')}
                            </Button>
                        )}
                    </article>
                ))}
            </section>
        </ProjectLayout>
    );
}
