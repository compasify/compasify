import {
    ArrowDownToLine,
    ArrowUpToLine,
    BetweenHorizontalEnd,
    BetweenHorizontalStart,
    BetweenVerticalEnd,
    BetweenVerticalStart,
    ClipboardPaste,
    Columns3,
    Copy,
    ExternalLink,
    FileUp,
    Group,
    Image,
    LayoutTemplate,
    ListPlus,
    ListTodo,
    Lock,
    LockOpen,
    type LucideIcon,
    Maximize,
    MessageSquarePlus,
    Pencil,
    Rows3,
    StickyNote,
    Trash2,
    Ungroup,
} from 'lucide-react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import type { Point, WhiteboardElement } from '@/lib/whiteboard/elements';
import type { Cell } from '@/lib/whiteboard/table';
import type { SelectionActions, TableChange } from './WhiteboardSelectionBar';

export const MENU_ICON = 'h-4 w-4 shrink-0 text-[var(--text-muted)]';

const CELL_CHANGES: { change: Exclude<TableChange, 'addRow' | 'addColumn' | 'head'>; icon: LucideIcon }[] = [
    { change: 'rowAbove', icon: BetweenHorizontalEnd },
    { change: 'rowBelow', icon: BetweenHorizontalStart },
    { change: 'columnBefore', icon: BetweenVerticalEnd },
    { change: 'columnAfter', icon: BetweenVerticalStart },
    { change: 'removeRow', icon: Rows3 },
    { change: 'removeColumn', icon: Columns3 },
];

export interface OpenMenu {
    x: number;
    y: number;
    /** The place on the board that was clicked. */
    at: Point;
    onElement: boolean;
    /** The cell of a table that was clicked. */
    cell?: Cell;
}

/** The menu of a right click, for the selection or for an empty place. */
export function WhiteboardMenu({
    menu,
    selected,
    units,
    can,
    actions,
    onAddSticky,
    onAddIssues,
    onComment,
    onTemplates,
    onPaste,
    onImport,
    onFit,
    onCopyImage,
    onClose,
    onClosed,
}: {
    menu: OpenMenu;
    selected: WhiteboardElement[];
    units: number;
    can: { edit: boolean; openIssue: boolean; convert: boolean; converting: boolean };
    actions: SelectionActions & { restack: (toFront: boolean) => void };
    onAddSticky: (at: Point) => void;
    onAddIssues: (at: Point) => void;
    /** Missing for people who may not comment. */
    onComment?: (at: Point) => void;
    onTemplates: () => void;
    onPaste: (at: Point) => void;
    onImport: () => void;
    onFit: () => void;
    onCopyImage: () => void;
    onClose: () => void;
    onClosed: () => void;
}) {
    const { t } = useTranslation();
    const comment = onComment && (
        <DropdownMenuItem onSelect={() => onComment(menu.at)}>
            <MessageSquarePlus className={MENU_ICON} />
            {t('whiteboardHub.comments.add')}
        </DropdownMenuItem>
    );
    const locked = selected.length > 0 && selected.every((el) => el.locked);
    return (
        <DropdownMenu open onOpenChange={(open) => !open && onClose()}>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    aria-hidden="true"
                    tabIndex={-1}
                    className="pointer-events-none fixed size-px opacity-0"
                    style={{ left: menu.x, top: menu.y }}
                />
            </DropdownMenuTrigger>
            <DropdownMenuContent
                side="right"
                align="start"
                sideOffset={2}
                collisionPadding={8}
                className="w-60"
                data-testid="whiteboard-menu"
                onContextMenu={(event) => event.preventDefault()}
                onCloseAutoFocus={(event) => {
                    event.preventDefault();
                    onClosed();
                }}
            >
                {!menu.onElement ? (
                    <>
                        <DropdownMenuItem onSelect={() => onAddSticky(menu.at)}>
                            <StickyNote className={MENU_ICON} />
                            {t('whiteboardHub.addSticky')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => onAddIssues(menu.at)}>
                            <ListPlus className={MENU_ICON} />
                            {t('whiteboardHub.addIssues')}
                        </DropdownMenuItem>
                        {comment}
                        <DropdownMenuItem onSelect={onTemplates}>
                            <LayoutTemplate className={MENU_ICON} />
                            {t('whiteboardHub.templates.title')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => onPaste(menu.at)}>
                            <ClipboardPaste className={MENU_ICON} />
                            {t('whiteboardHub.paste')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={onImport}>
                            <FileUp className={MENU_ICON} />
                            {t('whiteboardHub.import.title')}
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem onSelect={onFit}>
                            <Maximize className={MENU_ICON} />
                            {t('whiteboardHub.fit')}
                        </DropdownMenuItem>
                    </>
                ) : locked ? (
                    <DropdownMenuItem onSelect={() => actions.lock(false)}>
                        <LockOpen className={MENU_ICON} />
                        {t('whiteboardHub.unlock')}
                    </DropdownMenuItem>
                ) : (
                    <>
                        {can.edit && (
                            <DropdownMenuItem onSelect={actions.edit}>
                                <Pencil className={MENU_ICON} />
                                {t('whiteboardHub.editText')}
                            </DropdownMenuItem>
                        )}
                        {can.openIssue && (
                            <DropdownMenuItem onSelect={actions.openIssue}>
                                <ExternalLink className={MENU_ICON} />
                                {t('whiteboardHub.openIssue')}
                            </DropdownMenuItem>
                        )}
                        {can.convert && (
                            <DropdownMenuItem disabled={can.converting} onSelect={actions.convert}>
                                <ListTodo className={MENU_ICON} />
                                {t('whiteboardHub.convertSticky')}
                            </DropdownMenuItem>
                        )}
                        {comment}
                        <DropdownMenuItem onSelect={actions.duplicate}>
                            <Copy className={MENU_ICON} />
                            {t('whiteboardHub.duplicate')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={onCopyImage}>
                            <Image className={MENU_ICON} />
                            {t('whiteboardHub.copyImage')}
                        </DropdownMenuItem>
                        {menu.cell && selected.length === 1 && (
                            <>
                                <DropdownMenuSeparator />
                                {CELL_CHANGES.map(({ change, icon: Icon }) => (
                                    <DropdownMenuItem key={change} onSelect={() => actions.table(change)}>
                                        <Icon className={MENU_ICON} />
                                        {t(`whiteboardHub.table.${change}`)}
                                    </DropdownMenuItem>
                                ))}
                            </>
                        )}
                        <DropdownMenuSeparator />
                        {units > 1 && (
                            <DropdownMenuItem onSelect={actions.group}>
                                <Group className={MENU_ICON} />
                                {t('whiteboardHub.group')}
                            </DropdownMenuItem>
                        )}
                        {selected.some((el) => el.group) && (
                            <DropdownMenuItem onSelect={actions.ungroup}>
                                <Ungroup className={MENU_ICON} />
                                {t('whiteboardHub.ungroup')}
                            </DropdownMenuItem>
                        )}
                        <DropdownMenuItem onSelect={() => actions.lock(true)}>
                            <Lock className={MENU_ICON} />
                            {t('whiteboardHub.lock')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => actions.restack(true)}>
                            <ArrowUpToLine className={MENU_ICON} />
                            {t('whiteboardHub.toFront')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => actions.restack(false)}>
                            <ArrowDownToLine className={MENU_ICON} />
                            {t('whiteboardHub.toBack')}
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem className="text-[var(--danger-fg)]" onSelect={actions.remove}>
                            <Trash2 className="h-4 w-4 shrink-0" />
                            {t('common.delete')}
                        </DropdownMenuItem>
                    </>
                )}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
