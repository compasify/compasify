import { type MenuEntry, useMenuModel } from '@open-pencil/vue/editor/menu-model';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { keysOf, useCommandName } from './commands';
import { observed, useEngine, useInterfaceEditor } from './engine';
import { selectSimilar } from '@/lib/interface-design/similar';

function Entries({ entries }: { entries: readonly MenuEntry[] }) {
    const nameOf = useCommandName();
    return entries.map((entry, index) => {
        // eslint-disable-next-line react/no-array-index-key -- a menu is drawn once and never reordered
        if (entry.separator) return <DropdownMenuSeparator key={index} />;
        const name = nameOf(entry);
        if (entry.sub)
            return (
                <DropdownMenuSub key={entry.id ?? entry.label}>
                    <DropdownMenuSubTrigger>{name}</DropdownMenuSubTrigger>
                    <DropdownMenuSubContent className="max-h-96 overflow-y-auto">
                        <Entries entries={entry.sub} />
                    </DropdownMenuSubContent>
                </DropdownMenuSub>
            );
        return (
            <DropdownMenuItem
                key={entry.id ?? entry.label}
                disabled={entry.disabled}
                onSelect={() => (entry.onCheckedChange ? entry.onCheckedChange(!entry.checked) : entry.action?.())}
            >
                {name}
                {entry.shortcut && (
                    <span className="ml-auto pl-4 text-xs text-[var(--text-muted)]">{keysOf(entry.shortcut)}</span>
                )}
            </DropdownMenuItem>
        );
    });
}

/** What a right-click on the canvas or on a layer offers. */
export const InterfaceMenu = observed(function InterfaceMenu({
    at,
    onCopy,
    onCut,
    onPaste,
    onClose,
}: {
    at: { x: number; y: number };
    onCopy: () => void;
    onCut: () => void;
    onPaste: () => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const { canvasMenu, appMenu } = useEngine(useMenuModel);
    const entries = canvasMenu.value;
    const empty = entries.every((entry) => entry.separator || entry.disabled);
    return (
        <DropdownMenu open onOpenChange={(open) => !open && onClose()}>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    aria-hidden="true"
                    tabIndex={-1}
                    className="pointer-events-none fixed size-px opacity-0"
                    style={{ left: at.x, top: at.y }}
                />
            </DropdownMenuTrigger>
            <DropdownMenuContent
                side="right"
                align="start"
                sideOffset={2}
                collisionPadding={8}
                className="max-h-[80vh] w-64 overflow-y-auto"
                onCloseAutoFocus={(event) => event.preventDefault()}
            >
                {!empty && (
                    <>
                        <DropdownMenuItem onSelect={onCopy}>{t('interface.menu.copy')}</DropdownMenuItem>
                        <DropdownMenuItem onSelect={onCut}>{t('interface.menu.cut')}</DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => selectSimilar(editor)}>
                            {t('interface.menu.similar')}
                        </DropdownMenuItem>
                    </>
                )}
                <DropdownMenuItem onSelect={onPaste}>{t('interface.menu.paste')}</DropdownMenuItem>
                <DropdownMenuSeparator />
                <Entries entries={empty ? appMenu.value.slice(0, 2).flatMap((menu) => menu.items) : entries} />
            </DropdownMenuContent>
        </DropdownMenu>
    );
});
