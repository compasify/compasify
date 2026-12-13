import { expect, it } from 'vite-plus/test';
import {
    canCapturePinSnapshot,
    expectedPinRevision,
    latestPreferences,
    recordSettingsWrite,
    resolvePinnedView,
    withoutPin,
} from '../preferenceWrites';

it('keeps the complete confirmed snapshot and its CAS revision over a stale visit', () => {
    const confirmed = { _revision: 4, issueMode: 'modal', boardVersion: 5, weekends: true };
    const destination = { _revision: 2, issueMode: 'page', boardVersion: 1, weekends: true };
    expect(latestPreferences(destination, confirmed)).toBe(confirmed);

    const fresh = { ...destination, _revision: 5, boardVersion: 6 };
    expect(latestPreferences(fresh, confirmed)).toBe(fresh);
});

it('blocks creating a pin until the newly saved Board version has reached the rendered source', () => {
    const versionA = { _revision: 4, boardVersion: 101 };
    const versionB = { _revision: 5, boardVersion: 102 };
    expect(canCapturePinSnapshot(versionA, versionA, true)).toBe(false);
    expect(canCapturePinSnapshot(versionA, versionB, false)).toBe(false);
    const rendered = latestPreferences(versionA, versionB);
    expect(canCapturePinSnapshot(rendered, versionB, false)).toBe(true);
    expect(rendered.boardVersion).toBe(102);
});

it('rebases pin writes only across contiguous local settings writes with unchanged pins', () => {
    const pin = { id: 'first', kind: 'board', name: 'Board' };
    const baseline = { _revision: 4, pinnedViews: [pin] };
    const first = recordSettingsWrite({ ...baseline, _revision: 5 });
    const second = recordSettingsWrite({ ...baseline, _revision: 6 }, first);
    expect(expectedPinRevision(baseline, second)).toBe(6);
    expect(expectedPinRevision(baseline, recordSettingsWrite({ ...baseline, _revision: 7 }, first))).toBe(4);
    expect(
        expectedPinRevision(
            baseline,
            recordSettingsWrite({ _revision: 5, pinnedViews: [{ ...pin, name: 'Renamed' }] }),
        ),
    ).toBe(4);
    expect(expectedPinRevision(baseline)).toBe(4);
});

it('does not resolve a missing or wrong-kind pin as the default, and preserves the fragment on exit', () => {
    const url = '/projects/1/board?pinned=abc&board_query=1&q=work#section';
    expect(resolvePinnedView(url, 'board', [{ id: 'abc', kind: 'calendar' }])).toMatchObject({
        scope: 'abc',
        unavailable: true,
    });
    expect(
        resolvePinnedView('/projects/1/board?pinned=abc#section', 'board', [{ id: 'abc', kind: 'board' }]),
    ).toMatchObject({ scope: 'abc', unavailable: false });
    expect(resolvePinnedView('/projects/1/board#section', 'board')).toMatchObject({
        scope: 'board',
        unavailable: false,
    });
    expect(withoutPin(url)).toBe('/projects/1/board?q=work#section');
});
