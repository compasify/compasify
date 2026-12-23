const MINUTES_PER_UNIT: Record<string, number> = { w: 5 * 8 * 60, d: 8 * 60, h: 60, m: 1 };

/**
 * Minutes in a duration typed by a person: "1.5h", "1,5h", "1h30", "1:30", "1d 2h". A number on its own is hours.
 * Mirrors the server's `parse_entered_duration`, which has the final say.
 */
export function parseEnteredDuration(input: string): number | null {
    const text = input.trim().toLowerCase().replaceAll(',', '.');
    if (!text) return null;

    const clock = /^(\d+):([0-5]\d)$/.exec(text);
    if (clock) return Number(clock[1]) * 60 + Number(clock[2]);

    let total = 0;
    let previousUnit = '';
    let rest = text;
    while (rest) {
        const part = /^(\d+(?:\.\d+)?)\s*([a-z]?)\s*/.exec(rest);
        if (!part) return null;
        const value = Number(part[1]);
        const isWhole = !part[1].includes('.');
        const unit = part[2];
        rest = rest.slice(part[0].length);

        if (!unit) {
            if (rest) return null;
            if (previousUnit === 'h' && isWhole && value < 60) total += value;
            else if (!previousUnit) total += value * 60;
            else return null;
        } else {
            if (!(unit in MINUTES_PER_UNIT) || (unit === 'm' && !isWhole)) return null;
            total += value * MINUTES_PER_UNIT[unit];
        }
        previousUnit = unit;
    }
    return Math.round(total);
}

export function formatDuration(minutes: number): string {
    const hours = Math.floor(minutes / 60);
    const rest = minutes % 60;
    if (hours && rest) return `${hours}h ${rest}m`;
    return hours ? `${hours}h` : `${rest}m`;
}
