import { usePage } from '@inertiajs/react';
import { Hash, FolderKanban } from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import type { ChatChannel, ChatPerson } from '@/lib/chat/types';
import { apiRequest } from '@/lib/http';
import type { SharedPageProps } from '@/types/auth';
import { PeoplePicker } from './PeoplePicker';

interface Props {
    onClose: () => void;
    onOpen: (id: number) => void;
}

function Problem({ children }: { children: string | null }) {
    const { locale } = useTranslation();
    return children ? (
        <p role="alert" className="text-sm text-[var(--danger-fg)]">
            {serverMessage(children, locale)}
        </p>
    ) : null;
}

export function NewChannelDialog({ onClose, onOpen }: Props) {
    const { t } = useTranslation();
    const me = usePage<SharedPageProps>().props.auth?.user?.id;
    const [name, setName] = useState('');
    const [topic, setTopic] = useState('');
    const [isPrivate, setIsPrivate] = useState(false);
    const [people, setPeople] = useState<ChatPerson[]>([]);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function submit(event: FormEvent) {
        event.preventDefault();
        setBusy(true);
        const res = await apiRequest<{ id: number }>('/chat/channels', {
            method: 'POST',
            body: { name, topic, is_private: isPrivate, user_ids: people.map((person) => person.id) },
            fallbackError: t('chat.actionFailed'),
        });
        setBusy(false);
        if (res.ok && res.data) onOpen(res.data.id);
        else setError(res.error);
    }

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('chat.newChannel')}</DialogTitle>
                        <DialogDescription>{t('chat.newChannelHelp')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <form onSubmit={(event) => void submit(event)} className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="chat-channel-name">{t('chat.channelName')}</Label>
                        <Input
                            id="chat-channel-name"
                            value={name}
                            maxLength={80}
                            required
                            autoFocus
                            onChange={(event) => setName(event.target.value)}
                        />
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="chat-channel-topic">{t('chat.topic')}</Label>
                        <Input
                            id="chat-channel-topic"
                            value={topic}
                            maxLength={250}
                            onChange={(event) => setTopic(event.target.value)}
                        />
                    </div>
                    <div className="flex items-start gap-3">
                        <Switch id="chat-channel-private" checked={isPrivate} onCheckedChange={setIsPrivate} />
                        <div>
                            <Label htmlFor="chat-channel-private">{t('chat.privateChannel')}</Label>
                            <p className="text-xs text-[var(--text-muted)]">{t('chat.privateChannelHelp')}</p>
                        </div>
                    </div>
                    <div className="space-y-1.5">
                        <Label>{t('chat.addPeople')}</Label>
                        <PeoplePicker chosen={people} onChange={setPeople} exclude={me ? new Set([me]) : undefined} />
                    </div>
                    <Problem>{error}</Problem>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={busy || !name.trim()} data-testid="chat-create-channel">
                            {t('chat.createChannel')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function NewMessageDialog({ onClose, onOpen }: Props) {
    const { t } = useTranslation();
    const [people, setPeople] = useState<ChatPerson[]>([]);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function submit() {
        setBusy(true);
        const res = await apiRequest<{ id: number }>('/chat/direct', {
            method: 'POST',
            body: { user_ids: people.map((person) => person.id) },
            fallbackError: t('chat.actionFailed'),
        });
        setBusy(false);
        if (res.ok && res.data) onOpen(res.data.id);
        else setError(res.error);
    }

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('chat.newMessage')}</DialogTitle>
                        <DialogDescription>{t('chat.newMessageHelp')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <div className="space-y-4">
                    <PeoplePicker chosen={people} onChange={setPeople} />
                    <Problem>{error}</Problem>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="button"
                            disabled={busy || people.length === 0}
                            onClick={() => void submit()}
                            data-testid="chat-start-direct"
                        >
                            {t('chat.startConversation')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}

export function AddPeopleDialog({
    conversationId,
    isPrivate,
    members,
    onClose,
}: {
    conversationId: number;
    isPrivate: boolean;
    members: Set<number>;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [people, setPeople] = useState<ChatPerson[]>([]);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function submit() {
        setBusy(true);
        const res = await apiRequest(`/chat/${conversationId}/members`, {
            method: 'POST',
            body: { user_ids: people.map((person) => person.id) },
            fallbackError: t('chat.actionFailed'),
        });
        setBusy(false);
        if (res.ok) onClose();
        else setError(res.error);
    }

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('chat.addPeople')}</DialogTitle>
                        <DialogDescription>{t('chat.addPeopleHelp')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <div className="space-y-4">
                    <PeoplePicker
                        chosen={people}
                        onChange={setPeople}
                        exclude={members}
                        conversationId={isPrivate ? undefined : conversationId}
                    />
                    <Problem>{error}</Problem>
                    <div className="flex justify-end">
                        <Button type="button" disabled={busy || people.length === 0} onClick={() => void submit()}>
                            {t('chat.add')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}

export function BrowseChannelsDialog({ onClose, onOpen }: Props) {
    const { t } = useTranslation();
    const [channels, setChannels] = useState<ChatChannel[] | null>(null);
    const [failed, setFailed] = useState(false);
    const [query, setQuery] = useState('');

    useEffect(() => {
        void apiRequest<{ channels: ChatChannel[] }>('/chat/channels').then((res) => {
            setFailed(!res.ok);
            setChannels(res.data?.channels ?? []);
        });
    }, []);

    const shown = channels?.filter((channel) => channel.name.toLowerCase().includes(query.trim().toLowerCase())) ?? [];

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('chat.browseChannels')}</DialogTitle>
                        <DialogDescription>{t('chat.browseChannelsHelp')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <Input
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    placeholder={t('chat.findChannel')}
                    aria-label={t('chat.findChannel')}
                />
                <ul className="mt-2 h-80 overflow-y-auto" aria-busy={channels === null}>
                    {failed && <li className="p-2 text-sm text-[var(--danger-fg)]">{t('chat.loadFailed')}</li>}
                    {!failed && channels !== null && shown.length === 0 && (
                        <li className="p-2 text-sm text-[var(--text-muted)]">{t('chat.noChannels')}</li>
                    )}
                    {shown.map((channel) => {
                        const Icon = channel.kind === 'project' ? FolderKanban : Hash;
                        return (
                            <li key={channel.id}>
                                <button
                                    type="button"
                                    onClick={() => onOpen(channel.id)}
                                    className="flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2 py-2 text-left hover:bg-[var(--bg-hover)]"
                                >
                                    <Icon className="size-4 shrink-0 text-[var(--text-muted)]" />
                                    <span className="min-w-0 flex-1">
                                        <span className="block truncate text-sm font-medium">{channel.name}</span>
                                        {channel.topic && (
                                            <span className="block truncate text-xs text-[var(--text-muted)]">
                                                {channel.topic}
                                            </span>
                                        )}
                                    </span>
                                    {(channel.archived || channel.is_member) && (
                                        <span className="text-xs text-[var(--text-muted)]">
                                            {t(channel.archived ? 'chat.archived' : 'chat.joined')}
                                        </span>
                                    )}
                                </button>
                            </li>
                        );
                    })}
                </ul>
            </DialogContent>
        </Dialog>
    );
}
