import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import {
    copyFileSync,
    existsSync,
    mkdirSync,
    readdirSync,
    rmSync,
    statSync,
    unwatchFile,
    watchFile,
    writeFileSync,
} from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { sync } from './native-apps-sync.mjs';
import { pruneTargetTests } from './prune-target-tests.mjs';
import { buildInSharedCache } from './shared-cache-build.mjs';

const mode = process.argv[2];
const commands = { server: [], queue: ['queue:work'], reverb: ['reverb:start'], scheduler: ['schedule:work'] };
const roles = mode === 'full' ? Object.keys(commands) : mode === 'default' ? ['server', 'queue'] : [mode];
const suffix = process.platform === 'win32' ? '.exe' : '';
const binary = resolve(`target/debug/compasify${suffix}`);
const runtime = resolve('target/dev-runtime');
const marker = resolve(runtime, 'refresh');
const buildHashPattern = /[\\/]debug[\\/]build[\\/]([^\\/]+)[\\/]([^\\/]+)(?:[\\/]|$)/i;

function collectBuildHashes(value, out) {
    if (typeof value === 'string') {
        const match = buildHashPattern.exec(value);
        if (match) out.add(`${match[1]}/${match[2]}`.toLowerCase());
    } else if (Array.isArray(value)) {
        for (const item of value) collectBuildHashes(item, out);
    } else if (value && typeof value === 'object') {
        for (const nested of Object.values(value)) collectBuildHashes(nested, out);
    }
}

function newestMtime(dir) {
    let newest = 0;
    try {
        newest = statSync(dir).mtimeMs;
        for (const entry of readdirSync(dir, { withFileTypes: true })) {
            try {
                const mtime = statSync(join(dir, entry.name)).mtimeMs;
                if (mtime > newest) newest = mtime;
            } catch {}
        }
    } catch {}
    return newest;
}

function dirBytes(dir) {
    let total = 0;
    try {
        for (const entry of readdirSync(dir, { withFileTypes: true })) {
            const full = join(dir, entry.name);
            if (entry.isDirectory()) {
                total += dirBytes(full);
            } else {
                try {
                    total += statSync(full).size;
                } catch {}
            }
        }
    } catch {}
    return total;
}

// Cargo does not garbage-collect target/; remove stale build/incremental hashes
// while keeping every unit reported by the build that just succeeded.
function pruneTarget(cargoStdout) {
    const activeBuild = new Set();
    const activeIncremental = new Map();
    const upliftedBins = [];

    for (const line of cargoStdout.split(/\r?\n/)) {
        if (!line.startsWith('{')) continue;
        let msg;
        try {
            msg = JSON.parse(line);
        } catch {
            continue;
        }
        if (msg.reason !== 'compiler-artifact' && msg.reason !== 'build-script-executed') continue;
        const before = activeBuild.size;
        collectBuildHashes(msg, activeBuild);
        if (msg.reason === 'compiler-artifact') {
            const targetName = msg.target?.name;
            if (targetName && msg.package_id?.includes('path+file://')) {
                const key = targetName.replaceAll('-', '_');
                activeIncremental.set(key, (activeIncremental.get(key) ?? 0) + 1);
            }
            if (activeBuild.size === before && msg.target?.kind?.includes('bin') && targetName && msg.manifest_path) {
                const pkg = msg.package_id?.match(/#([^@]+)@/)?.[1] ?? basename(dirname(msg.manifest_path));
                upliftedBins.push({ pkg, marker: `bin-${targetName}.json` });
            }
        }
    }

    const buildRoot = resolve('target/debug/build');
    const incrementalRoot = resolve('target/debug/incremental');
    let removedBuild = 0;
    let removedIncremental = 0;
    let freedBytes = 0;

    if (activeBuild.size > 0 && existsSync(buildRoot)) {
        for (const { pkg, marker: binMarker } of upliftedBins) {
            const pkgDir = join(buildRoot, pkg);
            if (!existsSync(pkgDir)) continue;
            let bestHash = null;
            let bestMtime = -1;
            for (const entry of readdirSync(pkgDir, { withFileTypes: true })) {
                if (!entry.isDirectory()) continue;
                const fp = join(pkgDir, entry.name, 'fingerprint');
                if (!existsSync(join(fp, binMarker))) continue;
                const mtime = Math.max(newestMtime(fp), newestMtime(join(pkgDir, entry.name, 'out')));
                if (mtime > bestMtime) {
                    bestMtime = mtime;
                    bestHash = entry.name;
                }
            }
            if (bestHash) activeBuild.add(`${pkg}/${bestHash}`.toLowerCase());
        }

        for (const pkgEntry of readdirSync(buildRoot, { withFileTypes: true })) {
            if (!pkgEntry.isDirectory()) continue;
            const pkgDir = join(buildRoot, pkgEntry.name);
            let remaining = 0;
            for (const hashEntry of readdirSync(pkgDir, { withFileTypes: true })) {
                if (!hashEntry.isDirectory()) continue;
                const full = join(pkgDir, hashEntry.name);
                if (activeBuild.has(`${pkgEntry.name}/${hashEntry.name}`.toLowerCase())) {
                    remaining += 1;
                    continue;
                }
                freedBytes += dirBytes(full);
                try {
                    rmSync(full, { recursive: true, force: true });
                    removedBuild += 1;
                } catch {
                    remaining += 1;
                }
            }
            if (remaining === 0) {
                try {
                    rmSync(pkgDir, { recursive: true, force: true });
                } catch {}
            }
        }
    }

    if (activeIncremental.size > 0 && existsSync(incrementalRoot)) {
        const groups = new Map();
        for (const entry of readdirSync(incrementalRoot, { withFileTypes: true })) {
            if (!entry.isDirectory()) continue;
            const split = entry.name.lastIndexOf('-');
            if (split <= 0) continue;
            const crate = entry.name.slice(0, split);
            const full = join(incrementalRoot, entry.name);
            const list = groups.get(crate) ?? [];
            list.push({ full, mtime: newestMtime(full) });
            groups.set(crate, list);
        }
        for (const [crate, dirs] of groups) {
            const keep = activeIncremental.get(crate) ?? 0;
            dirs.sort((a, b) => b.mtime - a.mtime);
            for (const stale of dirs.slice(keep)) {
                freedBytes += dirBytes(stale.full);
                try {
                    rmSync(stale.full, { recursive: true, force: true });
                    removedIncremental += 1;
                } catch {}
            }
        }
    }

    if (removedBuild > 0 || removedIncremental > 0) {
        const mb = (freedBytes / (1024 * 1024)).toFixed(1);
        console.log(
            `Pruned stale target cache: ${removedBuild} build dir(s), ${removedIncremental} incremental dir(s) (~${mb} MB freed).`,
        );
    }
}

async function build() {
    sync(process.cwd(), process.env.NATIVE_APPS);
    // Tests compile the same crates, so reuse their cache. When another session is compiling there,
    // build in `target/` instead: the dev backend must never queue behind tests.
    if (await buildInSharedCache('target-tests', ['--bin', 'compasify'])) {
        // Replace rather than overwrite: Cargo hard-links this file into its own cache.
        mkdirSync(dirname(binary), { recursive: true });
        rmSync(binary, { force: true });
        copyFileSync(resolve(`target-tests/debug/compasify${suffix}`), binary);
        pruneTargetTests(process.cwd());
        return;
    }
    console.log('Another session is compiling in target-tests/. Building in target/ instead.');
    const stdout = execFileSync(
        'cargo',
        ['build', '--target-dir', 'target', '--bin', 'compasify', '--message-format=json-render-diagnostics'],
        { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['inherit', 'pipe', 'inherit'] },
    );
    pruneTarget(stdout);
    pruneTargetTests(process.cwd());
}

async function serve() {
    if (!Object.hasOwn(commands, roles[0])) throw new Error(`Unknown backend mode: ${mode}`);
    // Cargo is incremental; an earlier failed refresh must never restart a stale registry.
    await build();
    let children = [];
    let stopping = false;
    let slot = 0;

    async function stopChildren() {
        const old = children;
        children = [];
        await Promise.all(
            old.map(async (child) => {
                if (child.exitCode !== null || child.signalCode !== null || !child.pid) return;
                const exited = once(child, 'exit');
                child.kill();
                const timeout = setTimeout(() => child.kill('SIGKILL'), 5000);
                await exited;
                clearTimeout(timeout);
            }),
        );
    }

    async function shutdown(code) {
        if (stopping) return;
        stopping = true;
        unwatchFile(marker);
        process.exitCode = code;
        await stopChildren();
    }

    async function restart() {
        if (stopping) return;
        // Stage first: Windows locks running executables. Reuse two slots to bound disk usage.
        const snapshot = resolve(runtime, `${mode}-${slot}${suffix}`);
        copyFileSync(binary, snapshot);
        slot = 1 - slot;
        await stopChildren();
        if (stopping) return;
        console.log(`Starting ${roles.join(', ')}. Run npm run dev:refresh to reload Rust.`);
        for (const role of roles) {
            const child = spawn(snapshot, commands[role], { stdio: 'inherit' });
            children.push(child);
            child.on('error', (error) => {
                console.error(role, error);
                void shutdown(1);
            });
            child.on('exit', (code, signal) => {
                if (!children.includes(child)) return;
                console.error(`${role} exited: ${signal ?? code}`);
                void shutdown(code ?? 1);
            });
        }
    }

    process.on('SIGINT', () => shutdown(0));
    process.on('SIGTERM', () => shutdown(0));
    if (!existsSync(marker)) writeFileSync(marker, '');
    let pending = restart();
    watchFile(marker, { interval: 1000 }, (current, previous) => {
        if (!current.nlink || current.mtimeMs === previous.mtimeMs) return;
        pending = pending.then(restart).catch((error) => console.error('Backend refresh failed:', error));
    });
    await pending;
}

function runMigrate(args) {
    try {
        execFileSync(binary, ['migrate', ...args], { stdio: 'inherit' });
    } catch (error) {
        if (typeof error?.status === 'number') process.exit(error.status);
        if (error?.signal) process.exit(1);
        throw error;
    }
}

mkdirSync(runtime, { recursive: true });
if (mode === 'refresh') {
    await build();
    writeFileSync(marker, String(Date.now()));
    console.log('Build succeeded. Notified local backend sessions.');
} else if (mode === 'migrate') {
    const extraArgs = process.argv.slice(3);
    await build();
    runMigrate(extraArgs);
    writeFileSync(marker, String(Date.now()));
    console.log('Build and migrations succeeded. Notified local backend sessions.');
} else {
    await serve();
}
