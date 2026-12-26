import { defaultTheme, type Theme } from '@univerjs/presets';

// The editor also paints on a canvas, which cannot read the CSS variables of the app. These are the same colors as in
// app.css, laid over the editor's scales: it writes text with the dark end of the grays, and in dark mode uses that
// same end for its surfaces.
const primary = {
    50: '#E9F2FF',
    100: '#DCEBFF',
    200: '#CCE0FF',
    300: '#85B8FF',
    400: '#579DFF',
    500: '#388BFF',
    600: '#0C66E4',
    700: '#0055CC',
    800: '#0052CC',
    900: '#09326C',
};
const LIGHT: Theme = {
    ...defaultTheme,
    primary,
    gray: {
        0: '#FFFFFF',
        50: '#F7F8F9',
        100: '#F1F2F4',
        200: '#DFE1E6',
        300: '#B3B9C4',
        400: '#8590A2',
        500: '#626F86',
        600: '#44546F',
        700: '#2C3E5D',
        800: '#22344F',
        900: '#172B4D',
        1000: '#091E42',
    },
};
const DARK: Theme = {
    ...defaultTheme,
    primary: { ...primary, 600: '#579DFF', 700: '#388BFF', 800: '#1D5BBF', 900: '#1C2B41' },
    gray: {
        0: '#FFFFFF',
        // The canvas turns this one around for its headings, to the surface color of the app.
        50: '#D4D8DD',
        100: '#EBEEF1',
        200: '#DEE4EA',
        300: '#B6C2CF',
        400: '#8C9BAB',
        500: '#738496',
        600: '#454F59',
        700: '#38414A',
        800: '#282E33',
        900: '#1D2125',
        1000: '#161A1D',
    },
};

export const editorTheme = (dark: boolean): Theme => (dark ? DARK : LIGHT);

/** Text in menus and dialogs of the editor. */
export const EDITOR_FONT = '.univer-font-sans { font-family: var(--font-sans); }';
