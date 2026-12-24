import { useId, useState } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import {
    type Command,
    type Conflict,
    modes,
    redmineSync,
    type Side,
    strategies,
    type SyncStatus,
} from '@/lib/redmineSync';
import { SettingsField, SettingsNote } from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';

type Submit = (command: Command) => void;

function Review({ conflict, submit }: { conflict: Conflict; submit: Submit }) {
    const { t } = useTranslation();
    const name = useId();
    const [choice, setChoice] = useState<Side>();
    return (
        <fieldset data-testid="redmine-conflict" className="min-w-0 space-y-2">
            <legend className="font-medium">
                <bdi>{conflict.issue_key}</bdi> · {t(`redmine.sync.${conflict.field}`)}
            </legend>
            <div className="grid gap-2 sm:grid-cols-2">
                {(['source', 'compasify'] as const).map((side) => (
                    <label
                        key={side}
                        className="min-w-0 cursor-pointer rounded-md border border-[var(--border-default)] p-3 has-checked:border-[var(--accent-primary)]"
                    >
                        <span className="flex items-center gap-2 font-medium">
                            <input
                                name={name}
                                type="radio"
                                data-testid={'redmine-choose-' + side}
                                checked={choice === side}
                                onChange={() => setChoice(side)}
                            />
                            {t(`redmine.sync.${side}`)}
                        </span>
                        <bdi className="mt-1 block break-words whitespace-pre-wrap">
                            {side === 'source' ? conflict.source : conflict.local}
                        </bdi>
                    </label>
                ))}
            </div>
            <Button
                className="max-sm:h-11"
                type="button"
                size="sm"
                disabled={!choice}
                data-testid="redmine-resolve"
                onClick={() => choice && submit({ action: 'resolve', id: conflict.id, choice })}
            >
                {t('redmine.sync.resolve')}
            </Button>
        </fieldset>
    );
}

function Settings({ status, submit }: { status: SyncStatus; submit: Submit }) {
    const { t } = useTranslation();
    const fieldId = useId();
    const [mode, setMode] = useState(status.mode);
    const [strategy, setStrategy] = useState(status.strategy);
    const changed = mode !== status.mode || strategy !== status.strategy;
    const active = !changed && status.mode === 'bidirectional';

    if (!status.available) {
        if (status.mode === 'mirror') return <p>{t('redmine.sync.readOnly')}</p>;
        return (
            <>
                <SettingsNote role="alert" tone="warning">
                    {t('redmine.sync.unavailable')} {t(`redmine.sync.${status.mode}`)}
                </SettingsNote>
                {status.uncertain ? (
                    <p>
                        {t('redmine.sync.uncertain')}: {status.uncertain}
                    </p>
                ) : (
                    <>
                        <p>{t('redmine.sync.invalidate')}</p>
                        <Button type="button" onClick={() => submit({ action: 'mode', mode: 'mirror', strategy })}>
                            {t('redmine.sync.mirror')}
                        </Button>
                    </>
                )}
            </>
        );
    }
    return (
        <>
            {status.transport === 'live' ? (
                <SettingsNote tone="success">{t('redmine.sync.liveReady')}</SettingsNote>
            ) : (
                <SettingsNote tone="warning">{t('redmine.sync.testOnly')}</SettingsNote>
            )}
            <dl className="flex flex-wrap gap-x-5 gap-y-1" role="status">
                {(['pending', 'uncertain', 'blocked'] as const).map((count) => (
                    <div key={count} className="flex gap-2">
                        <dt>{t(`redmine.sync.${count}`)}</dt>
                        <dd className="font-medium">{status[count]}</dd>
                    </div>
                ))}
            </dl>
            <fieldset className="m-0 grid gap-3 border-0 p-0 sm:grid-cols-2" disabled={status.uncertain > 0}>
                <SettingsField id={`${fieldId}-mode`} label={t('syncWizard.mode')}>
                    <Select
                        value={mode}
                        disabled={status.uncertain > 0}
                        onValueChange={(val) => {
                            const next = modes.find((value) => value === val);
                            if (next) {
                                setMode(next);
                                if (next !== 'bidirectional') setStrategy(status.strategy);
                            }
                        }}
                    >
                        <SelectTrigger id={`${fieldId}-mode`} className="w-full" data-testid="redmine-sync-mode">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {modes.map((value) => (
                                <SelectItem key={value} value={value}>
                                    {t(`redmine.sync.${value}`)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </SettingsField>
                <SettingsField id={`${fieldId}-strategy`} label={t('redmine.sync.strategy')}>
                    <Select
                        disabled={status.uncertain > 0 || mode !== 'bidirectional'}
                        value={strategy}
                        onValueChange={(val) => {
                            const next = strategies.find((value) => value === val);
                            if (next) setStrategy(next);
                        }}
                    >
                        <SelectTrigger
                            id={`${fieldId}-strategy`}
                            className="w-full"
                            data-testid="redmine-sync-strategy"
                        >
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {strategies.map((value) => (
                                <SelectItem key={value} value={value}>
                                    {t(`redmine.sync.${value}`)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </SettingsField>
            </fieldset>
            {changed && (
                <>
                    <SettingsNote role="alert" tone="warning">
                        {t('redmine.sync.invalidate')}
                    </SettingsNote>
                    <Button
                        type="button"
                        data-testid="redmine-sync-apply"
                        onClick={() => submit({ action: 'mode', mode, strategy })}
                    >
                        {mode === 'bidirectional' ? t('redmine.sync.enable') : t('redmine.sync.apply')}
                    </Button>
                </>
            )}
            {status.uncertain > 0 && (
                <SettingsNote role="alert" tone="warning">
                    {t('redmine.sync.verify')}
                </SettingsNote>
            )}
            {active && (
                <Button
                    type="button"
                    variant="outline"
                    data-testid="redmine-sync-cycle"
                    onClick={() => submit({ action: 'cycle' })}
                >
                    {status.uncertain ? t('redmine.sync.readBack') : t('redmine.sync.run')}
                </Button>
            )}
            {active && !status.uncertain && (
                <>
                    <h4 className="font-medium">
                        {t('redmine.sync.queue')} ({status.conflicts.length})
                    </h4>
                    {status.conflicts.map((conflict) => (
                        <Review key={conflict.id} conflict={conflict} submit={submit} />
                    ))}
                </>
            )}
        </>
    );
}

type Props = {
    connectionId: number;
    perform: (work: () => Promise<void>) => Promise<void>;
};

export default function RedmineConflicts({ connectionId, perform }: Props) {
    const { t } = useTranslation();
    const [view, setView] = useState<Awaited<ReturnType<typeof redmineSync>>>();
    const [invalid, setInvalid] = useState(false);
    const [revision, setRevision] = useState(0);

    function load(command?: Command) {
        void perform(async () => {
            // Remove the old diff and all radio selections even if this request fails.
            setView(undefined);
            setInvalid(false);
            try {
                const next = await redmineSync(
                    connectionId,
                    command && view ? { command, status: view.status } : undefined,
                );
                setRevision((n) => n + 1);
                setView(next);
            } catch (code) {
                if (code !== 422) throw code;
                setInvalid(true);
            }
        });
    }

    return (
        <section className="space-y-3 border-t border-[var(--border-subtle)] pt-4 text-sm">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="font-semibold text-[var(--text-primary)]">{t('redmine.sync.title')}</h3>
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    className="max-sm:h-11"
                    data-testid="redmine-sync-open"
                    onClick={() => load()}
                >
                    {view ? t('syncWizard.refresh') : t('redmine.sync.open')}
                </Button>
            </div>
            {invalid && (
                <SettingsNote role="alert" tone="warning">
                    {t('redmine.sync.invalid')}
                </SettingsNote>
            )}
            {view?.stale && (
                <SettingsNote role="alert" tone="warning">
                    {t('redmine.sync.stale')}
                </SettingsNote>
            )}
            {view && <Settings key={revision} status={view.status} submit={load} />}
        </section>
    );
}
