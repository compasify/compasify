import { type MenuActionNode, type MenuEntry, useMenuModel } from '@open-pencil/vue/editor/menu-model';
import {
    CommandDialog,
    CommandEmpty,
    CommandGroup,
    CommandInput,
    CommandItem,
    CommandList,
    CommandShortcut,
} from '@/components/ui/command';
import { useTranslation } from '@/i18n';
import { keysOf, useCommandName } from './commands';
import { observed, useEngine } from './engine';

interface Item {
    entry: MenuActionNode;
    path: string;
}

const Commands = observed(function Commands({ onClose }: { onClose: () => void }) {
    const { t } = useTranslation();
    const nameOf = useCommandName();
    const { appMenu } = useEngine(useMenuModel);
    const flatten = (entries: readonly MenuEntry[], path: string): Item[] =>
        entries.flatMap((entry) => {
            if (entry.separator) return [];
            const name = path ? `${path}: ${nameOf(entry)}` : nameOf(entry);
            if (entry.sub) return flatten(entry.sub, name);
            return entry.disabled ? [] : [{ entry, path: name }];
        });
    return (
        <>
            <CommandInput placeholder={t('interface.palette.placeholder')} />
            <CommandList>
                <CommandEmpty>{t('interface.palette.empty')}</CommandEmpty>
                {appMenu.value.map(({ label, items }) => {
                    const commands = flatten(items, '');
                    if (commands.length === 0) return null;
                    return (
                        <CommandGroup key={label} heading={t(`interface.palette.${label}`)}>
                            {commands.map(({ entry, path }) => (
                                <CommandItem
                                    key={path}
                                    value={path}
                                    onSelect={() => {
                                        onClose();
                                        if (entry.onCheckedChange) entry.onCheckedChange(!entry.checked);
                                        else entry.action?.();
                                    }}
                                >
                                    {path}
                                    {entry.shortcut && <CommandShortcut>{keysOf(entry.shortcut)}</CommandShortcut>}
                                </CommandItem>
                            ))}
                        </CommandGroup>
                    );
                })}
            </CommandList>
        </>
    );
});

/** Every command that can run now, found by typing its name. */
export function CommandPalette({ open, onClose }: { open: boolean; onClose: () => void }) {
    return (
        <CommandDialog open={open} onOpenChange={(next) => !next && onClose()}>
            {open && <Commands onClose={onClose} />}
        </CommandDialog>
    );
}
