import { router } from '@inertiajs/react';
import { Archive, ArchiveRestore, LogOut, UserMinus, UserPlus } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import { refreshChat } from '@/lib/chat/store';
import type { ChatDetails, NotifyLevel } from '@/lib/chat/types';
import { apiRequest } from '@/lib/http';
import { AddPeopleDialog } from './ChatDialogs';
import { PersonAvatar } from './PersonAvatar';
import { SidePanel } from './SidePanel';

const LEVELS: NotifyLevel[] = ['all', 'mentions', 'none'];

export function DetailsPanel({
    details,
    me,
    onChanged,
    onClose,
}: {
    details: ChatDetails;
    me: number;
    onChanged: () => void;
    onClose: () => void;
}) {
    const { t, locale } = useTranslation();
    const [name, setName] = useState(details.name);
    const [topic, setTopic] = useState(details.topic);
    const [adding, setAdding] = useState(false);
    const isChannel = details.kind !== 'direct' && details.kind !== 'group';
    const path = `/chat/${details.id}`;

    async function run(url: string, method: 'PATCH' | 'DELETE', body?: unknown): Promise<boolean> {
        const res = await apiRequest(url, { method, body, fallbackError: t('chat.actionFailed') });
        if (!res.ok) toast.error(serverMessage(res.error ?? '', locale));
        else onChanged();
        return res.ok;
    }

    function save(event: FormEvent) {
        event.preventDefault();
        void run(path, 'PATCH', { name, topic });
    }

    async function leave() {
        if (!(await run(`${path}/members/${me}`, 'DELETE'))) return;
        void refreshChat();
        if (details.kind === 'private') router.visit('/chat');
    }

    return (
        <SidePanel title={t('chat.details')} onClose={onClose}>
            <div className="min-h-0 flex-1 space-y-6 overflow-y-auto p-4">
                {isChannel && details.can_manage && (
                    <form onSubmit={save} className="space-y-3">
                        <div className="space-y-1.5">
                            <Label htmlFor="chat-edit-name">{t('chat.channelName')}</Label>
                            <Input
                                id="chat-edit-name"
                                value={name}
                                maxLength={80}
                                required
                                onChange={(event) => setName(event.target.value)}
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="chat-edit-topic">{t('chat.topic')}</Label>
                            <Input
                                id="chat-edit-topic"
                                value={topic}
                                maxLength={250}
                                onChange={(event) => setTopic(event.target.value)}
                            />
                        </div>
                        <Button
                            type="submit"
                            size="sm"
                            disabled={!name.trim() || (name === details.name && topic === details.topic)}
                        >
                            {t('common.save')}
                        </Button>
                    </form>
                )}
                {details.is_member && details.notify && (
                    <div className="space-y-1.5">
                        <Label htmlFor="chat-notify">{t('chat.notifications')}</Label>
                        <Select
                            value={details.notify}
                            onValueChange={(notify) => void run(`${path}/membership`, 'PATCH', { notify })}
                        >
                            <SelectTrigger id="chat-notify">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {LEVELS.map((level) => (
                                    <SelectItem key={level} value={level}>
                                        {t(`chat.notify.${level}`)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                )}
                <section>
                    <div className="mb-2 flex items-center justify-between">
                        <h3 className="text-sm font-semibold">
                            {t('chat.membersCount', { count: details.members.length })}
                        </h3>
                        {isChannel && details.can_post && (
                            <Button type="button" variant="outline" size="sm" onClick={() => setAdding(true)}>
                                <UserPlus className="size-4" /> {t('chat.add')}
                            </Button>
                        )}
                    </div>
                    <ul className="space-y-0.5">
                        {details.members.map((member) => (
                            <li key={member.id} className="flex h-10 items-center gap-2.5 text-sm">
                                <PersonAvatar person={member} className="size-7 text-[10px]" />
                                <span className="min-w-0 flex-1 truncate">{member.name}</span>
                                {!member.is_active && (
                                    <span className="text-xs text-[var(--text-muted)]">{t('chat.left')}</span>
                                )}
                                {isChannel && member.is_owner && (
                                    <span className="text-xs text-[var(--text-muted)]">{t('chat.owner')}</span>
                                )}
                                {isChannel && details.can_manage && member.id !== me && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        aria-label={t('chat.removePerson', { name: member.name })}
                                        title={t('chat.removePerson', { name: member.name })}
                                        onClick={() => void run(`${path}/members/${member.id}`, 'DELETE')}
                                    >
                                        <UserMinus className="size-4" />
                                    </Button>
                                )}
                            </li>
                        ))}
                    </ul>
                </section>
                {isChannel && (details.is_member || details.can_manage) && (
                    <div className="flex flex-wrap gap-2 border-t border-[var(--border-default)] pt-4">
                        {details.is_member && (
                            <Button type="button" variant="outline" size="sm" onClick={() => void leave()}>
                                <LogOut className="size-4" /> {t('chat.leave')}
                            </Button>
                        )}
                        {details.can_manage && (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => void run(path, 'PATCH', { archived: !details.archived })}
                            >
                                {details.archived ? (
                                    <ArchiveRestore className="size-4" />
                                ) : (
                                    <Archive className="size-4" />
                                )}
                                {t(details.archived ? 'chat.restore' : 'chat.archive')}
                            </Button>
                        )}
                    </div>
                )}
            </div>
            {adding && (
                <AddPeopleDialog
                    conversationId={details.id}
                    isPrivate={details.kind === 'private'}
                    members={new Set(details.members.map((member) => member.id))}
                    onClose={() => {
                        setAdding(false);
                        onChanged();
                    }}
                />
            )}
        </SidePanel>
    );
}
