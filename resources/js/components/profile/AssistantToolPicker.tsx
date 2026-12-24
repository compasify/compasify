import { router } from '@inertiajs/react';
import { SlidersHorizontal } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ASSISTANT_TOOL_LABELS } from '@/i18n/assistantTools';
import type { AssistantTool, PersonalApiToken } from '@/types/org';

const GROUPS = ['issues', 'planning', 'docs', 'review', 'goals', 'admin'] as const;

export function everydayTools(tools: AssistantTool[]): Set<string> {
    return new Set(tools.filter((tool) => tool.everyday).map((tool) => tool.name));
}

/** The permissions a new key needs for the chosen tools, and nothing more. */
export function scopesFor(tools: AssistantTool[], chosen: Set<string>): string[] {
    const scopes = tools.filter((tool) => chosen.has(tool.name)).flatMap((tool) => tool.scope.split(' '));
    return [...new Set(['read:user', ...scopes])];
}

/** Null keeps the key on the default set, so it also gains everyday tools added later. */
export function selectionToSave(tools: AssistantTool[], chosen: Set<string>): string[] | null {
    const everyday = everydayTools(tools);
    const isDefault = everyday.size === chosen.size && [...everyday].every((name) => chosen.has(name));
    return isDefault ? null : [...chosen];
}

/** Mirrors how the server matches a key's permissions. */
export function missingScope(granted: string[], needed: string): string | undefined {
    const implied: Record<string, string[]> = {
        'read:issues': ['read:comments'],
        'write:issues': ['write:comments'],
        'read:projects': ['read:sprints', 'read:webhooks', 'read:docs', 'read:goals'],
        'write:projects': ['write:sprints', 'write:webhooks', 'write:docs', 'write:goals'],
    };
    return needed
        .split(' ')
        .find(
            (scope) =>
                !granted.some(
                    (held) =>
                        held === '*' ||
                        held === scope ||
                        held === scope.split(':')[0] ||
                        implied[held]?.includes(scope),
                ),
        );
}

const plain = (text: string) =>
    text
        .normalize('NFD')
        .replace(/\p{Diacritic}/gu, '')
        .replace(/đ/gi, 'd')
        .toLowerCase();

function ToolList({
    tools,
    chosen,
    onChange,
    scopes,
}: {
    tools: AssistantTool[];
    chosen: Set<string>;
    onChange: (next: Set<string>) => void;
    scopes?: string[];
}) {
    const { t, locale } = useTranslation();
    const [query, setQuery] = useState('');
    const labelOf = (tool: AssistantTool) => ASSISTANT_TOOL_LABELS[tool.name]?.[locale] ?? tool.name;
    const lacks = (tool: AssistantTool) => (scopes ? missingScope(scopes, tool.scope) : undefined);
    const matching = tools.filter((tool) => plain(`${labelOf(tool)} ${tool.name}`).includes(plain(query.trim())));

    const turn = (names: string[], on: boolean) => {
        const next = new Set(chosen);
        for (const name of names) {
            if (on) next.add(name);
            else next.delete(name);
        }
        onChange(next);
    };

    return (
        <div className="space-y-4">
            <Input
                type="search"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder={t('connectAi.tools.search')}
                aria-label={t('connectAi.tools.search')}
            />
            {matching.length === 0 && <p className="text-sm text-[var(--text-muted)]">{t('connectAi.tools.none')}</p>}
            {GROUPS.map((group) => {
                const rows = matching.filter((tool) => tool.group === group);
                if (rows.length === 0) return null;
                const available = rows.filter((tool) => !lacks(tool)).map((tool) => tool.name);
                const on = available.filter((name) => chosen.has(name)).length;
                const state = on === 0 ? false : on === available.length ? true : 'indeterminate';
                return (
                    <section key={group} className="space-y-2">
                        <label className="flex cursor-pointer items-center gap-2 text-sm font-semibold">
                            <Checkbox
                                checked={state}
                                disabled={available.length === 0}
                                onCheckedChange={() => turn(available, state !== true)}
                            />
                            <span>{t(`connectAi.tools.groups.${group}`)}</span>
                            <span className="text-xs font-normal text-[var(--text-muted)]">
                                {on}/{rows.length}
                            </span>
                        </label>
                        <div className="grid gap-x-4 gap-y-1.5 pl-6 sm:grid-cols-2">
                            {rows.map((tool) => {
                                const lacking = lacks(tool);
                                return (
                                    <label
                                        key={tool.name}
                                        title={
                                            lacking ? t('connectAi.tools.notPermitted', { scope: lacking }) : tool.name
                                        }
                                        className={`flex min-w-0 items-start gap-2 text-sm ${lacking ? 'opacity-50' : 'cursor-pointer'}`}
                                    >
                                        <Checkbox
                                            className="mt-0.5"
                                            checked={!lacking && chosen.has(tool.name)}
                                            disabled={lacking !== undefined}
                                            onCheckedChange={(checked) => turn([tool.name], checked === true)}
                                        />
                                        <span className="min-w-0">
                                            {labelOf(tool)}
                                            {lacking && (
                                                <span className="block text-xs text-[var(--text-muted)]">
                                                    {t('connectAi.tools.notPermitted', { scope: lacking })}
                                                </span>
                                            )}
                                        </span>
                                    </label>
                                );
                            })}
                        </div>
                    </section>
                );
            })}
        </div>
    );
}

function ToolDialogHeader({ title }: { title: string }) {
    const { t } = useTranslation();
    return (
        <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
            <DialogDescription>{t('connectAi.tools.hint')}</DialogDescription>
        </DialogHeader>
    );
}

/** Chooses the tools for a key that is about to be created. */
export function AssistantToolPicker({
    tools,
    chosen,
    onChange,
}: {
    tools: AssistantTool[];
    chosen: Set<string>;
    onChange: (next: Set<string>) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    return (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
            <p className="text-sm text-[var(--text-secondary)]">
                {t('connectAi.tools.summary', { count: chosen.size, total: tools.length })}
            </p>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogTrigger asChild>
                    <Button type="button" size="sm" variant="outline">
                        <SlidersHorizontal className="h-4 w-4" />
                        {t('connectAi.tools.choose')}
                    </Button>
                </DialogTrigger>
                <DialogContent className="max-w-2xl" header={<ToolDialogHeader title={t('connectAi.tools.title')} />}>
                    <ToolList tools={tools} chosen={chosen} onChange={onChange} />
                    <div className="flex flex-col-reverse gap-2 pt-4 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onChange(everydayTools(tools))}>
                            {t('connectAi.tools.reset')}
                        </Button>
                        <Button type="button" onClick={() => setOpen(false)}>
                            {t('connectAi.tools.done')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>
        </div>
    );
}

/** Changes the tools of an existing key. Its permissions stay, so tools beyond them cannot be turned on. */
export function AssistantKeyTools({ token, tools }: { token: PersonalApiToken; tools: AssistantTool[] }) {
    const { t } = useTranslation();
    const current = () => (token.mcp_tools ? new Set(token.mcp_tools) : everydayTools(tools));
    const [open, setOpen] = useState(false);
    const [saving, setSaving] = useState(false);
    const [chosen, setChosen] = useState(current);

    const save = () =>
        router.patch(
            `/profile/api-tokens/${token.id}`,
            { mcp_tools: selectionToSave(tools, chosen) },
            {
                preserveScroll: true,
                onStart: () => setSaving(true),
                onSuccess: () => setOpen(false),
                onFinish: () => setSaving(false),
            },
        );

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (next) setChosen(current());
                setOpen(next);
            }}
        >
            <DialogTrigger asChild>
                <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    className="ml-auto"
                    aria-label={t('connectAi.tools.edit', { name: token.name })}
                    title={t('connectAi.tools.choose')}
                >
                    <SlidersHorizontal className="h-4 w-4" />
                </Button>
            </DialogTrigger>
            <DialogContent
                className="max-w-2xl"
                header={<ToolDialogHeader title={t('connectAi.tools.edit', { name: token.name })} />}
            >
                <ToolList tools={tools} chosen={chosen} onChange={setChosen} scopes={token.scopes} />
                <p className="pt-3 text-xs text-[var(--text-muted)]">{t('connectAi.tools.reconnect')}</p>
                <div className="flex flex-col-reverse gap-2 pt-4 sm:flex-row sm:justify-end">
                    <Button type="button" variant="outline" onClick={() => setChosen(everydayTools(tools))}>
                        {t('connectAi.tools.reset')}
                    </Button>
                    <Button type="button" disabled={saving} onClick={save}>
                        {t('connectAi.tools.save')}
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
