// Run before Cargo: discovery changes dependency edges, not just generated Rust.
// Only trusted and reviewed source belongs in crates/. This is NOT a native sandbox.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
    existsSync,
    lstatSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const manifestName = 'compasify-app.json';
const sdk = 'compasify-app-sdk';
const sdkVersion = '=0.1.0';
const sample = '2e8281f63f05f424880041b149deb3ea35745d1293cbce4f40b0fcd62402d12e';
const reserved = new Set([
    'http-probe',
    'slack-chatops',
    'confluence-wiki',
    'dev-gitlab',
    'ldap-directory',
    'email-ingest',
    'oidc-sso',
    'oauth2-apps',
    'dev-github',
    'outbound-webhooks',
    'native-apps',
    sdk,
    'compasify',
    'compasify-cli',
]);

function check(ok, detail) {
    if (!ok) throw new Error(detail);
}

function regular(path) {
    const stat = lstatSync(path);
    check(stat.isFile() && stat.size <= 4 * 1024 * 1024, 'Expected bounded regular file: ' + path);
    return readFileSync(path);
}

const hash = (b) => createHash('sha256').update(b).digest('hex');

// Use Cargo's own TOML parser. No app scripts run, no external dependencies resolved,
// no app .cargo/config.toml loaded, and the input is outside the parent workspace.
function checkCargo(dir, id, version, targets) {
    check(!existsSync(join(dir, 'build.rs')), id + ': build scripts are not supported');
    const scratch = mkdtempSync(join(tmpdir(), 'compasify-app-manifest-'));
    try {
        mkdirSync(join(scratch, 'src'));
        writeFileSync(join(scratch, 'src/lib.rs'), '');
        writeFileSync(join(scratch, 'Cargo.toml'), regular(join(dir, 'Cargo.toml')));
        const result = JSON.parse(
            execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1', '--offline'], {
                cwd: scratch,
                encoding: 'utf8',
                stdio: ['ignore', 'pipe', 'pipe'],
            }),
        );
        const pkg = result.packages[0];
        check(
            result.packages.length === 1 && pkg.name === id && pkg.version === version,
            id + ': Cargo identity mismatch',
        );
        const lib = pkg.targets.find(
            (t) => t.crate_types.includes('rlib') || t.crate_types.includes('lib') || t.crate_types.includes('cdylib'),
        );
        check(
            lib &&
                lib.src_path === join(scratch, 'src/lib.rs') &&
                !pkg.targets.some((t) => t.kind.includes('custom-build')),
            id + ': expected src/lib.rs and no build script',
        );
        check(
            !targets.includes('native') || lib.crate_types.some((t) => t === 'lib' || t === 'rlib'),
            id + ': native requires rlib',
        );
        check(!targets.includes('wasm') || lib.crate_types.includes('cdylib'), id + ': wasm requires cdylib');
        const deps = pkg.dependencies;
        check(
            deps.filter((d) => d.kind === null).length === 1 &&
                deps.every(
                    (d) =>
                        d.name === sdk &&
                        !d.path &&
                        !d.rename &&
                        !d.registry &&
                        d.source === 'registry+https://github.com/rust-lang/crates.io-index' &&
                        !d.optional &&
                        ((d.kind === null && !d.target && d.features.length === 0) ||
                            (d.kind === 'dev' && d.features.every((f) => f === 'testing'))),
                ),
            id + ': only an SDK dependency is permitted',
        );
        check(
            deps.every((d) => d.req === sdkVersion),
            id + ': incompatible SDK; pin ' + sdk + ' ' + sdkVersion,
        );
        check(
            Object.values(pkg.features)
                .flat()
                .every((f) => !f.includes('/') && !f.startsWith('dep:')),
            id + ': no dependency feature forwarding',
        );
    } finally {
        rmSync(scratch, { recursive: true, force: true });
    }
}

// Frame each relative path and byte count to avoid ambiguous concatenations.
// Only the release inputs participate, not target/, dist/*.cpk, Cargo.lock or local keys.
function digest(dir) {
    const out = createHash('sha256');
    function add(path) {
        const full = join(dir, path);
        if (lstatSync(full).isDirectory()) {
            for (const name of readdirSync(full).sort()) {
                check(/^[a-zA-Z0-9_.-]+$/.test(name), 'Invalid release input: ' + name);
                add(path + '/' + name);
            }
        } else {
            const data = regular(full);
            out.update(path + '\0' + data.length + '\0').update(data);
        }
    }
    for (const file of ['Cargo.toml', manifestName, 'src', 'migrations', 'ui/dist']) {
        if (existsSync(join(dir, file))) add(file);
    }
    return out.digest('hex');
}

export function discover(root) {
    const crates = join(root, 'crates');
    const seen = new Set();
    const apps = [];
    for (const name of readdirSync(crates).sort()) {
        const dir = join(crates, name);
        const stat = lstatSync(dir);
        check(!stat.isSymbolicLink(), 'Linked crate roots are not supported');
        if (!stat.isDirectory() || !existsSync(join(dir, manifestName))) continue;
        const { manifest_version, id, version, targets, slot, database } = JSON.parse(
            regular(join(dir, manifestName)).toString('utf8'),
        );
        check(
            manifest_version === 1 &&
                typeof id === 'string' &&
                id.length <= 64 &&
                /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/.test(id),
            'Invalid app id: ' + name,
        );
        check(!seen.has(id), 'Duplicate app id: ' + id);
        seen.add(id);
        check(!reserved.has(id) && !id.startsWith('sync-') && !id.startsWith('compasify-'), 'Reserved app id: ' + id);
        check(/^[a-z][a-z0-9_-]{0,63}$/.test(name), 'Invalid app directory');
        check(typeof version === 'string' && /^\d+\.\d+\.\d+$/.test(version), 'Invalid app version: ' + id);
        check(
            Array.isArray(targets) &&
                targets.length &&
                new Set(targets).size === targets.length &&
                targets.every((t) => t === 'wasm' || t === 'native'),
            'Invalid app targets: ' + id,
        );
        check(
            lstatSync(join(dir, 'src')).isDirectory() && lstatSync(join(dir, 'src/lib.rs')).isFile(),
            'Expected regular app sources',
        );
        if (existsSync(join(dir, 'ui'))) check(lstatSync(join(dir, 'ui')).isDirectory(), 'Invalid ui directory');
        checkCargo(dir, id, version, targets);
        const source = digest(dir);
        if (id === 'test-cases')
            check(name === id && source === sample, 'Reserved Test Cases source mismatch: ' + source);
        const panel = slot === 'issue_detail_panel' ? hash(regular(join(dir, 'ui/dist/panel.js'))) : '';
        const migrations = (database?.migrations ?? []).map((step, i) => {
            const file = 'migrations/' + (i + 1) + '.json';
            check(
                step.version === i + 1 && hash(regular(join(dir, file))) === step.digest,
                'Invalid migration: ' + file,
            );
            return file;
        });
        apps.push({ name, id, version, source, panel, migrations, targets });
    }
    return apps;
}

function registration(app, index) {
    const base = '../../' + app.name + '/';
    const bytes = (file) => 'include_bytes!("' + base + file + '")';
    return [
        '        Registration {',
        '            id: "' + app.id + '",',
        '            manifest: include_str!("' + base + manifestName + '"),',
        '            digest: "' + app.source + '",',
        '            panel_digest: "' + app.panel + '",',
        '            panel: ' + (app.panel ? 'Some(' + bytes('ui/dist/panel.js') + ')' : 'None') + ',',
        '            migrations: &[' + app.migrations.map(bytes).join(', ') + '],',
        '            invoke: app_' + index + '::register(),',
        '        },',
    ].join('\n');
}

export function sync(root, mode = 'all', checkOnly = false) {
    check(mode === 'all' || mode === 'native-only', 'NATIVE_APPS must be all or native-only');
    const apps = discover(root);
    const selected = apps.filter(
        (app) => app.targets.includes('native') && (mode === 'all' || !app.targets.includes('wasm')),
    );
    const path = join(root, 'Cargo.toml');
    const current = regular(path).toString('utf8');
    const section = /^    # native-apps:begin\n(?:    "crates\/[a-z][a-z0-9_-]*",\n)*    # native-apps:end$/gm;
    check(current.match(section)?.length === 1, 'Missing or malformed native-apps workspace section');
    const rootToml = current.replace(
        section,
        [
            '    # native-apps:begin',
            ...apps.map((app) => '    "crates/' + app.name + '",'),
            '    # native-apps:end',
        ].join('\n'),
    );
    const deps = selected.map(
        (app, i) => 'app_' + i + ' = { package = "' + app.id + '", path = "../' + app.name + '" }',
    );
    const manifest = [
        '# Generated by scripts/native-apps-sync.mjs.',
        '[package]',
        'name = "native-apps"',
        'version = "0.1.0"',
        'edition = "2024"',
        'publish = false',
        '',
        '[dependencies]',
        'compasify-app-sdk = "' + sdkVersion + '"',
        ...deps,
        '',
        '[build-dependencies]',
        'sha2 = "0.11"',
        '',
    ].join('\n');
    const code = [
        '// Generated by scripts/native-apps-sync.mjs.',
        '#[rustfmt::skip]',
        'pub fn register_all() -> Vec<Registration> {',
        '    vec![',
        ...selected.map(registration),
        '    ]',
        '}',
        '',
    ].join('\n');
    const inputs = [
        '// Generated by scripts/native-apps-sync.mjs.',
        '&[',
        ...apps.map((app) => '    ("' + app.name + '", "' + app.source + '"),'),
        ']',
        '',
    ].join('\n');
    const writes = [
        [path, rootToml],
        ...[
            ['Cargo.toml', manifest],
            ['src/generated.rs', code],
            ['inputs.rs', inputs],
        ].map(([file, next]) => [join(root, 'crates/native-apps', file), next]),
    ];
    let changed = false;
    for (const [file, next] of writes) {
        if (existsSync(file) && regular(file).toString('utf8') === next) continue;
        check(!checkOnly, 'Native registry is stale: ' + file + '; run node scripts/native-apps-sync.mjs');
        mkdirSync(join(file, '..'), { recursive: true });
        writeFileSync(file, next);
        changed = true;
    }
    return changed;
}

if (resolve(process.argv[1] || '') === fileURLToPath(import.meta.url)) {
    const flag = process.argv[2];
    check(!flag || flag === '--check', 'Usage: node scripts/native-apps-sync.mjs [--check]');
    sync(process.cwd(), process.env.NATIVE_APPS, flag === '--check');
}
