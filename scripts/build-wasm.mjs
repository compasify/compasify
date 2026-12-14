import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';

const target = 'wasm32-unknown-unknown';
const cache = 'target-tests';
const selection = ['--locked', '-p', 'compasify-wasm', '--target', target];
const stdio = 'inherit';

// Match the direct dependency even if another workspace member uses a different version.
const tree = execFileSync(
    'cargo',
    ['tree', ...selection, '--depth', '1', '--prefix', 'none', '--edges', 'normal', '--color', 'never'],
    {
        encoding: 'utf8',
    },
);
const version = /^wasm-bindgen v(\d+\.\d+\.\d+)\b/m.exec(tree)?.[1];
if (!version) {
    throw new Error('Cannot determine the locked wasm-bindgen version for compasify-wasm.');
}

execFileSync('cargo', ['build', ...selection, '--lib', '--release', '--target-dir', cache], { stdio });

const root = `${cache}/wasm-bindgen-${version}`;
const cli = `${root}/bin/wasm-bindgen${process.platform === 'win32' ? '.exe' : ''}`;
function matchesVersion() {
    return (
        existsSync(cli) && execFileSync(cli, ['--version'], { encoding: 'utf8' }).trim() === `wasm-bindgen ${version}`
    );
}

if (!matchesVersion()) {
    execFileSync(
        'cargo',
        [
            'install',
            'wasm-bindgen-cli',
            '--force',
            '--locked',
            '--version',
            version,
            '--bin',
            'wasm-bindgen',
            '--root',
            root,
            '--target-dir',
            cache,
        ],
        { stdio },
    );
    if (!matchesVersion()) {
        throw new Error(`Expected wasm-bindgen ${version} at ${cli}`);
    }
}

// Publish the glue and its relative binary as one immutable revision after Vite cleans public/build.
const output = 'public/build/wasm';
const staging = mkdtempSync(`${cache}/compasify-wasm-`);
try {
    execFileSync(cli, ['--target', 'web', '--out-dir', staging, `${cache}/${target}/release/compasify_wasm.wasm`], {
        stdio,
    });
    const hash = createHash('sha256')
        .update(readFileSync(`${staging}/compasify_wasm.js`))
        .update(readFileSync(`${staging}/compasify_wasm_bg.wasm`))
        .digest('hex');
    cpSync(staging, `${output}/${hash}`, { recursive: true });

    writeFileSync(`${output}/manifest.json.tmp`, JSON.stringify({ hash }));
    renameSync(`${output}/manifest.json.tmp`, `${output}/manifest.json`);
} finally {
    rmSync(staging, { recursive: true, force: true });
}
