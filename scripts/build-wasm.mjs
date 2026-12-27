import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';

const target = 'wasm32-unknown-unknown';
const cache = 'target-tests';
const packages = ['compasify-wasm', 'compasify-design-wasm'];
const selection = ['--locked', ...packages.flatMap((name) => ['-p', name]), '--target', target];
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
    throw new Error('Cannot determine the locked wasm-bindgen version for the browser packages.');
}

// Cargo leaves local rustflags out of build scripts when it compiles for another target, so a custom
// Windows linker that relies on them cannot link here. Use the default one.
const env =
    process.platform === 'win32'
        ? { CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER: 'link.exe', ...process.env }
        : process.env;

execFileSync('cargo', ['build', ...selection, '--lib', '--release', '--target-dir', cache], { stdio, env });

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
        { stdio, env },
    );
    if (!matchesVersion()) {
        throw new Error(`Expected wasm-bindgen ${version} at ${cli}`);
    }
}

// Publish the glue and its relative binaries as one immutable revision after Vite cleans public/build.
const output = 'public/build/wasm';
const staging = mkdtempSync(`${cache}/compasify-wasm-`);
try {
    const content = createHash('sha256');
    for (const name of packages.map((name) => name.replaceAll('-', '_'))) {
        execFileSync(cli, ['--target', 'web', '--out-dir', staging, `${cache}/${target}/release/${name}.wasm`], {
            stdio,
        });
        content.update(readFileSync(`${staging}/${name}.js`)).update(readFileSync(`${staging}/${name}_bg.wasm`));
    }
    const hash = content.digest('hex');
    cpSync(staging, `${output}/${hash}`, { recursive: true });

    writeFileSync(`${output}/manifest.json.tmp`, JSON.stringify({ hash }));
    renameSync(`${output}/manifest.json.tmp`, `${output}/manifest.json`);
} finally {
    rmSync(staging, { recursive: true, force: true });
}
