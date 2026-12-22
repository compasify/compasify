import { beforeEach, describe, expect, test, vi } from 'vite-plus/test';
import { rememberCommandId, type SearchableCommand, searchCommands, splitRecent } from '../slashSearch';

const commands: SearchableCommand[] = [
    { id: 'heading1', titleKey: 'ui.cmdHeading1', descriptionKey: 'ui.cmdHeading1Desc' },
    { id: 'table', titleKey: 'ui.cmdTable', descriptionKey: 'ui.cmdTableDesc', keywords: ['bang'] },
    { id: 'divider', titleKey: 'ui.cmdDivider', descriptionKey: 'ui.cmdDividerDesc' },
];

describe('command search', () => {
    beforeEach(() => {
        const stored = new Map<string, string>();
        vi.stubGlobal('localStorage', {
            getItem: (key: string) => stored.get(key) ?? null,
            setItem: (key: string, value: string) => stored.set(key, value),
        });
    });

    test.each(['bang', 'bảng', 'BANG', 'table'])('finds the table block for "%s"', (query) => {
        expect(searchCommands(commands, query)[0]?.id).toBe('table');
    });

    test('keeps the given order when nothing is typed and returns nothing for gibberish', () => {
        expect(searchCommands(commands, ' ')).toEqual(commands);
        expect(searchCommands(commands, 'zzzz')).toEqual([]);
    });

    test('lists recently used commands once, newest first', () => {
        rememberCommandId('table');
        rememberCommandId('divider');
        const { recent, rest } = splitRecent(commands);
        expect(recent.map((command) => command.id)).toEqual(['divider', 'table']);
        expect(rest.map((command) => command.id)).toEqual(['heading1']);
    });
});
