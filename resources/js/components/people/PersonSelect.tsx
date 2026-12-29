import { Check, ChevronDown } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { cn, getInitials, stripDiacritics } from '@/lib/utils';

export interface PersonOption {
    id: number;
    name: string;
    email?: string | null;
    avatar_url?: string | null;
    is_suspended?: boolean;
}

/** A choice that is not a person, such as "Unassigned". */
export interface PersonExtraOption {
    value: string;
    label: string;
}

const byId = (person: PersonOption) => String(person.id);
const fold = (text: string) => stripDiacritics(text).toLowerCase();

/** Every typed word must appear in the name or email, with or without Vietnamese marks. */
function matchesPerson(_value: string, search: string, keywords?: string[]): number {
    const text = fold((keywords ?? []).join(' '));
    return fold(search)
        .split(/\s+/)
        .every((word) => text.includes(word))
        ? 1
        : 0;
}

/** Search box and list of people, for a popover or a submenu. */
export function PersonList<T extends PersonOption>({
    people,
    selected,
    extraOptions = [],
    personValue = byId,
    listClassName,
    onSelect,
}: {
    people: readonly T[];
    selected: readonly string[];
    extraOptions?: readonly PersonExtraOption[];
    personValue?: (person: T) => string;
    listClassName?: string;
    /** `person` is missing for an extra option. */
    onSelect: (value: string, person?: T) => void;
}) {
    const { t } = useTranslation();
    // Someone suspended cannot be chosen, but stays listed where they already are the choice.
    const choices = people.filter((person) => !person.is_suspended || selected.includes(personValue(person)));
    const mark = (value: string) => (
        <Check
            className={cn(
                'ml-auto size-3.5 shrink-0 text-[var(--accent-fg)]',
                !selected.includes(value) && 'invisible',
            )}
        />
    );
    return (
        <Command filter={matchesPerson} defaultValue={selected[0]}>
            <CommandInput autoFocus placeholder={t('approvalReview.searchPeople')} />
            <CommandList className={cn('max-h-72', listClassName)}>
                <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                <CommandGroup>
                    {extraOptions.map((option) => (
                        <CommandItem
                            key={option.value}
                            value={option.value}
                            keywords={[option.label]}
                            onSelect={() => onSelect(option.value)}
                        >
                            <span className="truncate">{option.label}</span>
                            {mark(option.value)}
                        </CommandItem>
                    ))}
                    {choices.map((person) => (
                        <CommandItem
                            key={person.id}
                            value={personValue(person)}
                            keywords={[person.name, person.email ?? '']}
                            onSelect={() => onSelect(personValue(person), person)}
                        >
                            <Avatar className="size-6 text-[9px]" aria-hidden="true">
                                {person.avatar_url && <AvatarImage src={person.avatar_url} alt="" />}
                                <AvatarFallback className="bg-[var(--accent-subtle)] text-[length:inherit] text-[var(--accent-fg)]">
                                    {getInitials(person.name)}
                                </AvatarFallback>
                            </Avatar>
                            <span className="min-w-0">
                                <span className="block truncate">{person.name}</span>
                                {person.email && (
                                    <span className="block truncate text-[11px] text-[var(--text-muted)]">
                                        {person.email}
                                    </span>
                                )}
                            </span>
                            {mark(personValue(person))}
                        </CommandItem>
                    ))}
                </CommandGroup>
            </CommandList>
        </Command>
    );
}

interface TriggerProps {
    id?: string;
    className?: string;
    disabled?: boolean;
    placeholder?: string;
    'aria-label'?: string;
    'data-testid'?: string;
}

function PersonPopover({
    open,
    onOpenChange,
    label,
    isPlaceholder,
    children,
    className,
    placeholder,
    ...trigger
}: TriggerProps & {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    label: ReactNode;
    isPlaceholder: boolean;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        // Modal, so the list also scrolls when it opens from a dialog.
        <Popover modal open={open} onOpenChange={onOpenChange}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    role="combobox"
                    aria-expanded={open}
                    className={cn(
                        'flex h-9 w-full cursor-pointer items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-3 py-1.5 text-left text-sm text-[var(--text-primary)] transition-colors hover:border-[var(--border-strong)] focus:ring-2 focus:ring-[var(--focus-ring)] focus:ring-offset-1 focus:ring-offset-[var(--bg-canvas)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-50',
                        className,
                    )}
                    {...trigger}
                >
                    <span className={cn('min-w-0 truncate', isPlaceholder && 'text-[var(--text-muted)]')}>
                        {isPlaceholder ? (placeholder ?? t('common.selectPlaceholder')) : label}
                    </span>
                    <ChevronDown className="size-4 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent
                align="start"
                className="w-[max(var(--radix-popover-trigger-width),18rem)] max-w-[calc(100vw-2rem)] p-0"
            >
                {children}
            </PopoverContent>
        </Popover>
    );
}

/** Chooses one person by searching. Use it instead of a `Select` wherever the options are people. */
export function PersonSelect<T extends PersonOption>({
    people,
    value,
    onValueChange,
    extraOptions = [],
    personValue = byId,
    defaultOpen = false,
    onOpenChange,
    ...trigger
}: TriggerProps & {
    people: readonly T[];
    value: string;
    onValueChange: (value: string) => void;
    extraOptions?: readonly PersonExtraOption[];
    /** What a person is saved as; the id unless told otherwise. */
    personValue?: (person: T) => string;
    defaultOpen?: boolean;
    onOpenChange?: (open: boolean) => void;
}) {
    const [open, setOpen] = useState(defaultOpen);
    const change = (next: boolean) => {
        setOpen(next);
        onOpenChange?.(next);
    };
    const label =
        extraOptions.find((option) => option.value === value)?.label ??
        people.find((person) => personValue(person) === value)?.name;
    return (
        <PersonPopover open={open} onOpenChange={change} label={label} isPlaceholder={label === undefined} {...trigger}>
            <PersonList
                people={people}
                selected={[value]}
                extraOptions={extraOptions}
                personValue={personValue}
                onSelect={(next) => {
                    if (next !== value) onValueChange(next);
                    change(false);
                }}
            />
        </PersonPopover>
    );
}

/** The same search opened from a trigger of your own, such as an avatar button in a row. */
export function PersonMenu<T extends PersonOption>({
    people,
    value,
    onSelect,
    extraOptions,
    tooltip,
    align = 'start',
    children,
}: {
    people: readonly T[];
    value: string;
    onSelect: (value: string, person?: T) => void;
    extraOptions?: readonly PersonExtraOption[];
    tooltip?: string;
    align?: 'start' | 'end';
    /** One button. */
    children: ReactNode;
}) {
    const [open, setOpen] = useState(false);
    const trigger = <PopoverTrigger asChild>{children}</PopoverTrigger>;
    return (
        <Popover modal open={open} onOpenChange={setOpen}>
            {tooltip ? (
                <Tooltip>
                    <TooltipTrigger asChild>{trigger}</TooltipTrigger>
                    <TooltipContent>{tooltip}</TooltipContent>
                </Tooltip>
            ) : (
                trigger
            )}
            <PopoverContent align={align} className="w-72 max-w-[calc(100vw-2rem)] p-0">
                <PersonList
                    people={people}
                    selected={[value]}
                    extraOptions={extraOptions}
                    onSelect={(next, person) => {
                        setOpen(false);
                        if (next !== value) onSelect(next, person);
                    }}
                />
            </PopoverContent>
        </Popover>
    );
}

/** Chooses several people by searching; the list stays open between choices. */
export function PersonMultiSelect({
    people,
    value,
    onValueChange,
    ...trigger
}: TriggerProps & {
    people: readonly PersonOption[];
    value: readonly number[];
    onValueChange: (value: number[]) => void;
}) {
    const [open, setOpen] = useState(false);
    const names = people.filter((person) => value.includes(person.id)).map((person) => person.name);
    return (
        <PersonPopover
            open={open}
            onOpenChange={setOpen}
            label={names.join(', ')}
            isPlaceholder={names.length === 0}
            {...trigger}
        >
            <PersonList
                people={people}
                selected={value.map(String)}
                onSelect={(_, person) => {
                    if (!person) return;
                    onValueChange(
                        value.includes(person.id) ? value.filter((id) => id !== person.id) : [...value, person.id],
                    );
                }}
            />
        </PersonPopover>
    );
}
