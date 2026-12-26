import {
    AlignCenter,
    AlignCenterHorizontal,
    AlignCenterVertical,
    AlignEndHorizontal,
    AlignEndVertical,
    AlignHorizontalDistributeCenter,
    AlignLeft,
    AlignRight,
    AlignStartHorizontal,
    AlignStartVertical,
    AlignVerticalDistributeCenter,
    ArrowLeftRight,
    ArrowRight,
    BetweenHorizontalStart,
    BetweenVerticalStart,
    Bold,
    Copy,
    CornerDownRight,
    ExternalLink,
    Group,
    LayoutGrid,
    ListTodo,
    Lock,
    LockOpen,
    type LucideIcon,
    Minus,
    PaintBucket,
    PanelTop,
    Pencil,
    SlidersHorizontal,
    Spline,
    SquareDashed,
    Trash2,
    Ungroup,
    UserRound,
} from 'lucide-react';
import { useLayoutEffect, useRef } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { Arrangement } from '@/lib/whiteboard/arrange';
import {
    ARROWS,
    ROUTES,
    routeOf,
    TEXT_ALIGNS,
    TEXT_SIZES,
    type WhiteboardColor,
    type WhiteboardElement,
} from '@/lib/whiteboard/elements';
import { ColorDots, Divider, FLOATING_BAR, FloatingButton, floatingButton, StrokeSizes } from './WhiteboardPalette';

const ARRANGEMENTS: { how: Arrangement; icon: LucideIcon }[] = [
    { how: 'left', icon: AlignStartVertical },
    { how: 'center', icon: AlignCenterVertical },
    { how: 'right', icon: AlignEndVertical },
    { how: 'top', icon: AlignStartHorizontal },
    { how: 'middle', icon: AlignCenterHorizontal },
    { how: 'bottom', icon: AlignEndHorizontal },
    { how: 'spreadX', icon: AlignHorizontalDistributeCenter },
    { how: 'spreadY', icon: AlignVerticalDistributeCenter },
    { how: 'tidy', icon: LayoutGrid },
];
const ALIGN_ICONS = { left: AlignLeft, center: AlignCenter, right: AlignRight };
const ROUTE_ICONS = { curve: Spline, elbow: CornerDownRight, straight: Minus };
const ARROW_ICONS = { end: ArrowRight, both: ArrowLeftRight, none: Minus };

function Row({ label, children }: { label: string; children: React.ReactNode }) {
    return (
        <div className="flex items-center gap-3">
            <span className="w-20 shrink-0 text-xs text-[var(--text-muted)]">{label}</span>
            <div className="flex items-center gap-0.5">{children}</div>
        </div>
    );
}

export type TableChange =
    | 'addRow'
    | 'addColumn'
    | 'head'
    | 'rowAbove'
    | 'rowBelow'
    | 'columnBefore'
    | 'columnAfter'
    | 'removeRow'
    | 'removeColumn';

export interface SelectionActions {
    style: (patch: Partial<WhiteboardElement>) => void;
    paint: (color: WhiteboardColor) => void;
    arrange: (how: Arrangement) => void;
    group: () => void;
    ungroup: () => void;
    lock: (locked: boolean) => void;
    convert: () => void;
    openLink: () => void;
    table: (change: TableChange) => void;
    openIssue: () => void;
    edit: () => void;
    duplicate: () => void;
    remove: () => void;
    focusCanvas: () => void;
}

/** What can be done with the selected elements, shown beside them. */
export function WhiteboardSelectionBar({
    selected,
    units,
    can,
    actions,
    above,
    style,
}: {
    selected: WhiteboardElement[];
    /** How many separate things are selected; a group counts as one. */
    units: number;
    can: { edit: boolean; openIssue: boolean; convert: boolean; converting: boolean };
    actions: SelectionActions;
    /** Whether the bar is above the selection. */
    above: boolean;
    style: React.CSSProperties;
}) {
    const { t } = useTranslation();
    // As wide as its buttons, so it can only be kept inside the canvas once it is drawn.
    const ref = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
        const node = ref.current;
        const room = node?.parentElement?.clientWidth;
        if (!node || !room) return;
        const half = node.offsetWidth / 2 + 8;
        // Clear of the rail at the right edge, which makes way on a phone.
        const furthest = room - half - (room > 640 ? 48 : 0);
        node.style.left = `${Math.max(Math.min(Number(style.left), furthest), Math.min(half, room / 2))}px`;
        // A second row of buttons goes up, not over the selection.
        if (above) node.style.top = `${Math.max(12, Number(style.top) - Math.max(0, node.offsetHeight - 44))}px`;
    });
    const bar = {
        ref,
        role: 'toolbar',
        'aria-label': t('whiteboardHub.selectionTools'),
        className: cn(FLOATING_BAR, 'absolute z-10 w-max max-w-[calc(100%-1rem)] -translate-x-1/2 flex-wrap'),
        style,
        'data-testid': 'whiteboard-selection-toolbar',
    };
    if (selected.every((el) => el.locked)) {
        return (
            <div {...bar}>
                <FloatingButton
                    icon={LockOpen}
                    label={t('whiteboardHub.unlock')}
                    shortcut="Ctrl+Shift+L"
                    onClick={() => actions.lock(false)}
                    data-testid="whiteboard-unlock"
                />
            </div>
        );
    }

    const every = (test: (el: WhiteboardElement) => boolean, among = selected) => among.length > 0 && among.every(test);
    const colorable = selected.filter((el) => !['issue', 'image', 'stamp', 'link'].includes(el.type));
    const lettered = selected.filter((el) => ['sticky', 'text', 'shape', 'section', 'note', 'table'].includes(el.type));
    const aligned = lettered.filter((el) => el.type !== 'section');
    const shapes = selected.filter((el) => el.type === 'shape');
    const stickies = selected.filter((el) => el.type === 'sticky');
    const table = selected.length === 1 && selected[0].type === 'table' ? selected[0] : null;
    const isLink = selected.length === 1 && selected[0].type === 'link';
    const connectors = selected.filter((el) => el.type === 'connector');
    const lines = selected.filter((el) => el.type === 'connector' || el.type === 'draw');
    const styled = lettered.length > 0 || lines.length > 0;
    const thickness = lines[0]?.stroke ?? 2;
    const keepFocus = (event: Event) => {
        event.preventDefault();
        actions.focusCanvas();
    };

    return (
        <div {...bar}>
            {colorable.length > 0 && (
                <>
                    <ColorDots value={(color) => every((el) => el.color === color, colorable)} onPick={actions.paint} />
                    <Divider />
                </>
            )}
            {styled && (
                <Popover>
                    <PopoverTrigger asChild>
                        <button
                            type="button"
                            title={t('whiteboardHub.style')}
                            aria-label={t('whiteboardHub.style')}
                            className={floatingButton()}
                            data-testid="whiteboard-style"
                        >
                            <SlidersHorizontal className="h-4 w-4" />
                        </button>
                    </PopoverTrigger>
                    <PopoverContent align="center" className="w-auto space-y-2 p-3" onCloseAutoFocus={keepFocus}>
                        {lettered.length > 0 && (
                            <Row label={t('whiteboardHub.textStyle')}>
                                {TEXT_SIZES.map((size) => (
                                    <button
                                        key={size}
                                        type="button"
                                        title={t(`whiteboardHub.sizes.${size}`)}
                                        aria-label={t(`whiteboardHub.sizes.${size}`)}
                                        aria-pressed={every((el) => (el.size ?? 'm') === size, lettered)}
                                        onClick={() => actions.style({ size })}
                                        className={cn(
                                            floatingButton(every((el) => (el.size ?? 'm') === size, lettered)),
                                            'text-xs font-semibold uppercase',
                                        )}
                                    >
                                        {size}
                                    </button>
                                ))}
                                <FloatingButton
                                    icon={Bold}
                                    label={t('whiteboardHub.bold')}
                                    shortcut="Ctrl+B"
                                    active={every((el) => Boolean(el.bold), lettered)}
                                    onClick={() =>
                                        actions.style({
                                            bold: every((el) => Boolean(el.bold), lettered) ? undefined : true,
                                        })
                                    }
                                />
                            </Row>
                        )}
                        {aligned.length > 0 && (
                            <Row label={t('whiteboardHub.textAlign')}>
                                {TEXT_ALIGNS.map((align) => (
                                    <FloatingButton
                                        key={align}
                                        icon={ALIGN_ICONS[align]}
                                        label={t(`whiteboardHub.arrange.${align}`)}
                                        active={every(
                                            (el) => (el.align ?? (el.type === 'shape' ? 'center' : 'left')) === align,
                                            aligned,
                                        )}
                                        onClick={() => actions.style({ align })}
                                    />
                                ))}
                            </Row>
                        )}
                        {connectors.length > 0 && (
                            <>
                                <Row label={t('whiteboardHub.route')}>
                                    {ROUTES.map((route) => (
                                        <FloatingButton
                                            key={route}
                                            icon={ROUTE_ICONS[route]}
                                            label={t(`whiteboardHub.routes.${route}`)}
                                            active={every((el) => routeOf(el) === route, connectors)}
                                            onClick={() => actions.style({ route })}
                                        />
                                    ))}
                                </Row>
                                <Row label={t('whiteboardHub.arrowheads')}>
                                    {ARROWS.map((arrows) => (
                                        <FloatingButton
                                            key={arrows}
                                            icon={ARROW_ICONS[arrows]}
                                            label={t(`whiteboardHub.arrows.${arrows}`)}
                                            active={every((el) => (el.arrows ?? 'end') === arrows, connectors)}
                                            onClick={() => actions.style({ arrows })}
                                        />
                                    ))}
                                </Row>
                            </>
                        )}
                        {(lines.length > 0 || shapes.length > 0) && (
                            <Row label={t('whiteboardHub.line')}>
                                {lines.length > 0 && (
                                    <StrokeSizes
                                        value={
                                            every((el) => (el.stroke ?? 2) === thickness, lines) ? thickness : undefined
                                        }
                                        onPick={(stroke) => actions.style({ stroke })}
                                    />
                                )}
                                {(shapes.length > 0 || connectors.length > 0) && (
                                    <FloatingButton
                                        icon={SquareDashed}
                                        label={t('whiteboardHub.dashed')}
                                        active={every((el) => Boolean(el.dash), [...shapes, ...connectors])}
                                        onClick={() =>
                                            actions.style({
                                                dash: every((el) => Boolean(el.dash), [...shapes, ...connectors])
                                                    ? undefined
                                                    : true,
                                            })
                                        }
                                    />
                                )}
                                {shapes.length > 0 && (
                                    <FloatingButton
                                        icon={PaintBucket}
                                        label={t('whiteboardHub.filled')}
                                        active={every((el) => !el.hollow, shapes)}
                                        onClick={() =>
                                            actions.style({
                                                hollow: every((el) => !el.hollow, shapes) ? true : undefined,
                                            })
                                        }
                                    />
                                )}
                            </Row>
                        )}
                    </PopoverContent>
                </Popover>
            )}
            {table && (
                <>
                    <FloatingButton
                        icon={BetweenHorizontalStart}
                        label={t('whiteboardHub.table.addRow')}
                        onClick={() => actions.table('addRow')}
                        data-testid="whiteboard-table-row"
                    />
                    <FloatingButton
                        icon={BetweenVerticalStart}
                        label={t('whiteboardHub.table.addColumn')}
                        onClick={() => actions.table('addColumn')}
                        data-testid="whiteboard-table-column"
                    />
                    <FloatingButton
                        icon={PanelTop}
                        label={t('whiteboardHub.table.head')}
                        active={Boolean(table.head)}
                        aria-pressed={Boolean(table.head)}
                        onClick={() => actions.table('head')}
                    />
                </>
            )}
            {isLink && (
                <FloatingButton icon={ExternalLink} label={t('whiteboardHub.link.open')} onClick={actions.openLink} />
            )}
            {stickies.length === selected.length && (
                <FloatingButton
                    icon={UserRound}
                    label={t('whiteboardHub.showAuthor')}
                    active={every((el) => Boolean(el.signed), stickies)}
                    aria-pressed={every((el) => Boolean(el.signed), stickies)}
                    onClick={() =>
                        actions.style({ signed: every((el) => Boolean(el.signed), stickies) ? undefined : true })
                    }
                    data-testid="whiteboard-signed"
                />
            )}
            {units > 1 && (
                <Popover>
                    <PopoverTrigger asChild>
                        <button
                            type="button"
                            title={t('whiteboardHub.arrangeTitle')}
                            aria-label={t('whiteboardHub.arrangeTitle')}
                            className={floatingButton()}
                            data-testid="whiteboard-arrange"
                        >
                            <AlignStartVertical className="h-4 w-4" />
                        </button>
                    </PopoverTrigger>
                    <PopoverContent
                        align="center"
                        className="grid w-auto grid-cols-3 gap-0.5 p-1"
                        onCloseAutoFocus={keepFocus}
                    >
                        {ARRANGEMENTS.map(({ how, icon }) => (
                            <FloatingButton
                                key={how}
                                icon={icon}
                                label={t(`whiteboardHub.arrange.${how}`)}
                                disabled={(how === 'spreadX' || how === 'spreadY') && units < 3}
                                onClick={() => actions.arrange(how)}
                                data-testid={`whiteboard-arrange-${how}`}
                            />
                        ))}
                    </PopoverContent>
                </Popover>
            )}
            {selected.length > 1 && units > 1 && (
                <FloatingButton
                    icon={Group}
                    label={t('whiteboardHub.group')}
                    shortcut="Ctrl+G"
                    onClick={actions.group}
                    data-testid="whiteboard-group"
                />
            )}
            {units === 1 && selected.some((el) => el.group) && (
                <FloatingButton
                    icon={Ungroup}
                    label={t('whiteboardHub.ungroup')}
                    shortcut="Ctrl+Shift+G"
                    onClick={actions.ungroup}
                    data-testid="whiteboard-ungroup"
                />
            )}
            {can.convert && (
                <FloatingButton
                    icon={ListTodo}
                    label={t('whiteboardHub.convertSticky')}
                    disabled={can.converting}
                    onClick={actions.convert}
                    data-testid="whiteboard-convert"
                />
            )}
            {can.openIssue && (
                <FloatingButton icon={ExternalLink} label={t('whiteboardHub.openIssue')} onClick={actions.openIssue} />
            )}
            {can.edit && (
                <FloatingButton
                    icon={Pencil}
                    label={t(
                        connectors.length > 0
                            ? 'whiteboardHub.connectorLabel'
                            : isLink
                              ? 'whiteboardHub.link.edit'
                              : 'whiteboardHub.editText',
                    )}
                    shortcut="Enter"
                    onClick={actions.edit}
                />
            )}
            <FloatingButton
                icon={Copy}
                label={t('whiteboardHub.duplicate')}
                shortcut="Ctrl+D"
                onClick={actions.duplicate}
            />
            <FloatingButton
                icon={Lock}
                label={t('whiteboardHub.lock')}
                shortcut="Ctrl+Shift+L"
                onClick={() => actions.lock(true)}
                data-testid="whiteboard-lock"
            />
            <FloatingButton
                icon={Trash2}
                label={t('common.delete')}
                shortcut="Del"
                className="text-[var(--danger-fg)]"
                onClick={actions.remove}
            />
        </div>
    );
}
