import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { sync } from './native-apps-sync.mjs';

function fixture(t) {
    const root = mkdtempSync(join(tmpdir(), 'native-app-test-'));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    mkdirSync(join(root, 'crates'));
    const write = (name, body) => {
        const file = join(root, name);
        mkdirSync(join(file, '..'), { recursive: true });
        writeFileSync(file, body);
    };
    write('Cargo.toml', '[workspace]\nmembers = [\n    # native-apps:begin\n    # native-apps:end\n]\n');
    const read = (name) => readFileSync(join(root, name), 'utf8');
    const app = (id, targets = ['native', 'wasm'], name = id, extra = {}) => {
        const dir = 'crates/' + name + '/';
        write(
            dir + 'Cargo.toml',
            '[package]\nname = "' +
                id +
                '"\nversion = "1.0.0"\nedition = "2024"\n[lib]\ncrate-type = ["cdylib", "rlib"]\n[dependencies]\ncompasify-app-sdk = "=0.1.0"\n',
        );
        write(dir + 'src/lib.rs', '// ' + id);
        write(
            dir + 'compasify-app.json',
            JSON.stringify({ manifest_version: 1, id, version: '1.0.0', targets, ...extra }),
        );
    };
    return { root, app, read, write, registry: () => read('crates/native-apps/src/generated.rs') };
}

test('empty registry, addition, deterministic replay, and source removal', (t) => {
    const { root, app, read, registry } = fixture(t);
    assert.ok(sync(root));
    const empty = registry();
    assert.equal(sync(root), false);
    app('zebra');
    app('alpha');
    assert.throws(() => sync(root, 'all', true), /stale/);
    assert.ok(sync(root));
    assert.equal(sync(root, 'all', true), false);
    const generated = registry();
    assert.ok(generated.indexOf('id: "alpha"') < generated.indexOf('id: "zebra"'));
    assert.match(read('Cargo.toml'), /"crates\/alpha"/);
    assert.match(read('crates/native-apps/Cargo.toml'), /package = "zebra"/);
    for (const dir of ['alpha', 'zebra']) rmSync(join(root, 'crates', dir), { recursive: true });
    assert.ok(sync(root));
    assert.equal(registry(), empty);
    assert.doesNotMatch(read('Cargo.toml'), /alpha|zebra/);
    assert.doesNotMatch(read('crates/native-apps/Cargo.toml'), /alpha|zebra/);
});

test('native-only excludes dual crates from dependency edges and never links wasm-only', (t) => {
    const { root, app, registry, read } = fixture(t);
    app('native-app', ['native']);
    app('dual');
    app('package-only', ['wasm']);
    sync(root);
    assert.match(registry(), /id: "dual"/);
    assert.doesNotMatch(registry(), /package-only/);
    sync(root, 'native-only');
    assert.match(registry(), /id: "native-app"/);
    assert.doesNotMatch(read('crates/native-apps/Cargo.toml'), /dual|package-only/);
    assert.match(read('Cargo.toml'), /crates\/dual/);
    assert.throws(() => sync(root, 'bad'), /NATIVE_APPS/);
});

test('duplicate, invalid, reserved and substituted Test Cases identities fail before writes', (t) => {
    const { root, app } = fixture(t);
    app('okay', ['native'], 'alpha');
    app('okay', ['native'], 'beta');
    assert.throws(() => sync(root), /Duplicate/);
    for (const id of ['-invalid', 'sync-jira', 'ldap-directory', 'test-cases', 'http-probe']) {
        app(id, ['native'], 'beta');
        assert.throws(() => sync(root), /Invalid app id|Reserved/);
    }
});

test('only canonical target sets can enter the workspace', (t) => {
    const { root, app } = fixture(t);
    for (const targets of [[], ['wasm', 'wasm'], ['native', 'legacy'], null]) {
        app('sample', targets);
        assert.throws(() => sync(root), /Invalid app targets/);
    }
});

test('Cargo resolves a single compatible SDK dependency and rejects unsupported edges', (t) => {
    const { root, app, read, write } = fixture(t);
    app('sample');
    const path = 'crates/sample/Cargo.toml';
    const original = read(path);
    for (const addition of [
        'reqwest = "0.13"',
        '[build-dependencies]\ntokio-postgres = "0.7"',
        '[target.\'cfg(unix)\'.dependencies]\ntokio = "1"',
    ]) {
        write(path, original + addition + '\n');
        assert.throws(() => sync(root), /only an SDK dependency/);
    }
    write(path, original.replace('=0.1.0', '=0.2.0'));
    assert.throws(() => sync(root), /incompatible SDK/);
    write(path, original);
    write('crates/sample/build.rs', '');
    assert.throws(() => sync(root), /build scripts/);
});

test('digest and embedded bytes track the same release without local artifacts', (t) => {
    const { root, app, registry, write } = fixture(t);
    const migration = '[]';
    const digest = createHash('sha256').update(migration).digest('hex');
    app('sample', ['native'], 'sample', {
        slot: 'issue_detail_panel',
        database: { migrations: [{ version: 1, digest }] },
    });
    write('crates/sample/ui/dist/panel.js', 'export {};');
    write('crates/sample/migrations/1.json', migration);
    sync(root);
    const before = registry();
    assert.match(before, /ui\/dist\/panel\.js/);
    assert.match(before, /migrations\/1\.json/);
    write('crates/sample/target/local', 'test');
    assert.equal(sync(root), false);
    write('crates/sample/src/lib.rs', '// change');
    assert.throws(() => sync(root, 'all', true), /stale/);
    sync(root);
    assert.notEqual(registry(), before);
    write('crates/sample/migrations/1.json', '[1]');
    assert.throws(() => sync(root), /Invalid migration/);
});
