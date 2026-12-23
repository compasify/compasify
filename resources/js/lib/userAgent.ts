const BROWSERS: [RegExp, string][] = [
    [/Edg(?:e|A|iOS)?\//, 'Edge'],
    [/OPR\/|Opera/, 'Opera'],
    [/SamsungBrowser\//, 'Samsung Internet'],
    [/Electron\//, 'Electron'],
    [/Firefox\/|FxiOS\//, 'Firefox'],
    [/Chrome\/|CriOS\//, 'Chrome'],
    [/Safari\//, 'Safari'],
];

const SYSTEMS: [RegExp, string][] = [
    [/iPhone|iPad|iPod/, 'iOS'],
    [/Android/, 'Android'],
    [/Windows/, 'Windows'],
    [/Mac OS X|Macintosh/, 'macOS'],
    [/CrOS/, 'ChromeOS'],
    [/Linux/, 'Linux'],
];

/** Turns a raw user agent into "Chrome · Windows"; null when neither part is recognised. */
export function describeUserAgent(userAgent: string | null | undefined): string | null {
    if (!userAgent) return null;
    const match = (list: [RegExp, string][]) => list.find(([pattern]) => pattern.test(userAgent))?.[1];
    return [match(BROWSERS), match(SYSTEMS)].filter(Boolean).join(' · ') || null;
}
