// Build unsigned packages first. Signing runs separately, without Cargo, app
// source or network. The server must independently authenticate every bundle.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, lstatSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { discover } from './native-apps-sync.mjs';

const [mode, work, cli, key, publicKey] = process.argv.slice(2);
if (!['test', 'prepare', 'sign'].includes(mode) || !work || !cli)
    throw new Error('Expected test|prepare|sign WORKDIR CLI [KEY PUBLIC_KEY_FILE]');
const root = process.cwd();
const input = resolve(work, 'unsigned');
const output = resolve(work, 'bundled-apps');
const tool = resolve(cli);
const run = (cwd, ...args) =>
    execFileSync(tool, ['app', ...args], { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
if (mode !== 'sign') {
    mkdirSync(input, { recursive: true });
    for (const app of discover(root)) {
        const dir = join(root, 'crates', app.name);
        if (mode === 'test' && app.targets.includes('native'))
            execFileSync('cargo', ['test', '--locked', '-p', app.id], { cwd: root, stdio: 'inherit' });
        if (!app.targets.includes('wasm')) continue;
        if (mode === 'test') run(dir, 'test', '--wasm');
        const name = app.id + '-' + app.version + '.cpk';
        run(dir, 'pack');
        copyFileSync(join(dir, 'dist', name), join(input, name));
    }
} else {
    mkdirSync(output, { recursive: true });
    const entries = readdirSync(input).sort();
    if (entries.length && !(key && publicKey && existsSync(key) && existsSync(publicKey)))
        throw new Error('Expected protected signing key and separately pinned public key');
    for (const entry of entries) {
        const match = /^([a-z][a-z0-9-]*)-(\d+\.\d+\.\d+)\.cpk$/.exec(entry);
        if (!match || !lstatSync(join(input, entry)).isFile()) throw new Error('Unexpected bundled app input');
        const pin = readFileSync(publicKey, 'utf8').trim();
        if (!/^[a-f0-9]{64}$/.test(pin)) throw new Error('Invalid publisher public key pin');
        const path = join(output, entry);
        run(root, 'sign', join(input, entry), '--key', resolve(key), '--out', path);
        const proof = run(root, 'verify', path, '--public-key', pin);
        if (!proof.startsWith(match[1] + '@' + match[2] + ' sha256:')) throw new Error('Bundle identity mismatch');
    }
}
