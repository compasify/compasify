import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

// The host has exact ABI profiles even in builds without the sample crate.
// Review any profile change and its matching SHA together, not just whitespace.
const profiles = [
    ['compasify-app.json', 'v1.json', '979fe4ee774e45d1ef68953be42ea7ba49d78c77f30f68655001a7935703ba2a'],
    ['compasify-app-v2.json', 'v2.json', 'ba25780b98e687274f6618dba99734ffe914d38ae6426c276a7863dd722f5a88'],
    [
        'examples/http-probe/compasify-app.json',
        'http-probe.json',
        'fab3d214e3907760e13b8bb0efc58a2e403e758dacd57ad51aeb64432d8183e1',
    ],
    ['migrations/1.json', '1.json', 'd3476704a29717d893f81a0c36e2c1c52a4ddaf4837e1a5cf4a770c3131d7aeb'],
    ['migrations/2.json', '2.json', '01b1f9c661563ff0785d61562af67aeb6074847f5be9a957c131236bd032f4b5'],
];
const guest = 'crates/test-cases/';
const host = 'crates/compasify-apps/src/actions/apps/host/profiles/';
const hasSource = existsSync(guest) || readFileSync('Cargo.toml', 'utf8').includes('"crates/test-cases"');

for (const [file, profile, sha] of profiles) {
    test('canonical profile: ' + profile, () => {
        const bytes = readFileSync(host + profile);
        const canonical = Buffer.from(JSON.stringify(JSON.parse(bytes.toString('utf8'))));
        assert.deepEqual(bytes, canonical, 'expected compact UTF-8 with no trailing newline');
        assert.equal(createHash('sha256').update(bytes).digest('hex'), sha);
        if (hasSource)
            assert.deepEqual(readFileSync(guest + file), bytes, 'guest must match the reviewed host profile');
    });
}

test('both manifest revisions pin the same migration bytes as the host', () => {
    for (const version of [1, 2]) {
        const { database } = JSON.parse(readFileSync(host + 'v' + version + '.json', 'utf8'));
        assert.equal(database.version, version);
        assert.equal(database.migrations.length, version);
        for (const [index, migration] of database.migrations.entries()) {
            assert.equal(migration.version, index + 1);
            const bytes = readFileSync(host + migration.version + '.json');
            assert.equal(createHash('sha256').update(bytes).digest('hex'), migration.digest);
        }
    }
});
