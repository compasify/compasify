type Versioned = { _revision?: number };
export function latestPreferences<T extends Versioned>(initial: T, confirmed: T | undefined): T {
    return confirmed && (confirmed._revision ?? 0) > (initial._revision ?? 0) ? confirmed : initial;
}

export function canCapturePinSnapshot(source: Versioned, confirmed: Versioned | undefined, saving: boolean) {
    return !saving && (source._revision ?? 0) >= (confirmed?._revision ?? 0);
}

type PinPreferences = Versioned & {
    pinnedViews?: { id: string; kind: string; name: string }[];
    pinnedLists?: { id: number; name: string }[];
};

export type SettingsWrite = { from: number; snapshot: PinPreferences };

export function recordSettingsWrite(snapshot: PinPreferences, previous?: SettingsWrite): SettingsWrite {
    // A revision gap means another writer committed between our settings writes.
    const from = (snapshot._revision ?? 0) - 1;
    return { from: previous?.snapshot._revision === from ? previous.from : from, snapshot };
}

export function expectedPinRevision(baseline: PinPreferences, previous?: SettingsWrite) {
    const expected = baseline._revision ?? 0;
    if (!previous || expected < previous.from || expected >= (previous.snapshot._revision ?? 0)) return expected;
    const pins = (snapshot: PinPreferences) =>
        JSON.stringify([
            snapshot.pinnedViews?.map(({ id, kind, name }) => [id, kind, name]) ?? [],
            snapshot.pinnedLists?.map(({ id }) => id) ?? [],
        ]);
    return pins(baseline) === pins(previous.snapshot) ? previous.snapshot._revision : expected;
}

export function resolvePinnedView<T extends { id: string; kind: string }>(url: string, kind: string, pins: T[] = []) {
    const id = new URL(url, 'http://project.local').searchParams.get('pinned');
    const pin = pins.find((view) => view.id === id && view.kind === kind);
    return { pin, scope: id ?? kind, unavailable: id !== null && !pin };
}

export function withoutPin(url: string) {
    const destination = new URL(url, 'http://project.local');
    destination.searchParams.delete('pinned');
    destination.searchParams.delete('board_query');
    return `${destination.pathname}${destination.search}${destination.hash}`;
}
