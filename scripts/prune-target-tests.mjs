import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// Per test suite, not in total: evicting a suite makes its next run compile from scratch.
// Two keeps `cargo check --tests` and `cargo test` warm side by side.
const DEFAULT_KEEP_PER_TEST_SUITE = 2;
const KEEP_PER_WORKSPACE_TARGET = 2;
const DEFAULT_MAX_GB = Number(process.env.COMPASIFY_TARGET_TESTS_MAX_GB || '30');
const TEN_MINUTES_MS = 10 * 60 * 1000;
const ONE_HOUR_MS = 60 * 60 * 1000;
const ONE_DAY_MS = 24 * ONE_HOUR_MS;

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

function isTargetTestsBusy() {
    if (process.platform !== 'win32') return false;
    const script =
        'Get-CimInstance Win32_Process | Where-Object { ' +
        "$_.Name -match '^(cargo|rustc|rust-lld|lld-link)\\.exe$' -or " +
        "($_.ExecutablePath -and $_.ExecutablePath -match 'target-tests') " +
        '} | Select-Object -First 1 -ExpandProperty ProcessId';
    for (const shell of ['pwsh', 'powershell']) {
        try {
            const out = execFileSync(shell, ['-NoProfile', '-NonInteractive', '-Command', script], {
                encoding: 'utf8',
                stdio: ['ignore', 'pipe', 'ignore'],
                timeout: 5000,
            }).trim();
            return out.length > 0;
        } catch {}
    }
    return false;
}

function workspaceCrateNames(root) {
    const names = new Set(['app', 'compasify', 'build_script_build']);
    const cratesDir = join(root, 'crates');
    if (existsSync(cratesDir)) {
        for (const entry of readdirSync(cratesDir, { withFileTypes: true })) {
            if (entry.isDirectory()) names.add(entry.name.replaceAll('-', '_'));
        }
    }
    const appsDir = join(root, 'apps');
    if (existsSync(appsDir)) {
        for (const entry of readdirSync(appsDir, { withFileTypes: true })) {
            if (entry.isDirectory()) names.add(entry.name.replaceAll('-', '_'));
        }
    }
    return names;
}

function readFingerprint(hashDir) {
    const fpDir = join(hashDir, 'fingerprint');
    if (!existsSync(fpDir)) return null;
    try {
        const jsonName = readdirSync(fpDir).find((name) => name.endsWith('.json'));
        if (!jsonName) return null;
        // Cargo writes 64-bit hashes, which lose digits as numbers.
        const parsed = JSON.parse(readFileSync(join(fpDir, jsonName), 'utf8'), (_key, value, context) =>
            typeof value === 'number' && !Number.isSafeInteger(value) ? context.source : value,
        );
        const mtime = Math.max(newestMtime(fpDir), newestMtime(join(hashDir, 'out')));
        return { marker: jsonName, parsed, mtime };
    } catch {
        return null;
    }
}

function removeDir(full, stats, kind) {
    const bytes = dirBytes(full);
    try {
        rmSync(full, { recursive: true, force: true });
        stats[kind] += 1;
        stats.freedBytes += bytes;
        return true;
    } catch {
        return false;
    }
}

function prunePass(root, targetDir, limits, stats) {
    const now = Date.now();
    const debugDir = join(targetDir, 'debug');
    const buildRoot = join(debugDir, 'build');
    const incrementalRoot = join(debugDir, 'incremental');
    let latestRustc = null;

    if (existsSync(buildRoot)) {
        const compasifyDir = join(buildRoot, 'compasify');
        if (existsSync(compasifyDir)) {
            const grouped = new Map();
            for (const entry of readdirSync(compasifyDir, { withFileTypes: true })) {
                if (!entry.isDirectory()) continue;
                const full = join(compasifyDir, entry.name);
                const fp = readFingerprint(full);
                if (!fp) {
                    if (now - newestMtime(full) > TEN_MINUTES_MS) removeDir(full, stats, 'removedBuild');
                    continue;
                }
                if (fp.marker === 'lib-app.json' && fp.parsed?.rustc != null) {
                    if (!latestRustc || fp.mtime > latestRustc.mtime) {
                        latestRustc = { hash: fp.parsed.rustc, mtime: fp.mtime };
                    }
                }
                const list = grouped.get(fp.marker) ?? [];
                list.push({ full, mtime: fp.mtime });
                grouped.set(fp.marker, list);
            }

            for (const [marker, list] of grouped) {
                list.sort((a, b) => b.mtime - a.mtime);
                const keep = marker.startsWith('test-') ? limits.keepPerTestSuite : marker.startsWith('bin-') ? 1 : 2;
                for (const stale of list.slice(keep)) {
                    removeDir(stale.full, stats, 'removedBuild');
                }
            }
        }

        for (const pkgEntry of readdirSync(buildRoot, { withFileTypes: true })) {
            if (!pkgEntry.isDirectory() || pkgEntry.name === 'compasify') continue;
            const pkgDir = join(buildRoot, pkgEntry.name);
            const buckets = new Map();
            let remaining = 0;

            for (const hashEntry of readdirSync(pkgDir, { withFileTypes: true })) {
                if (!hashEntry.isDirectory()) continue;
                const full = join(pkgDir, hashEntry.name);
                const fp = readFingerprint(full);
                if (!fp) {
                    if (now - newestMtime(full) > TEN_MINUTES_MS && removeDir(full, stats, 'removedBuild')) continue;
                    remaining += 1;
                    continue;
                }
                if (
                    latestRustc &&
                    fp.parsed?.rustc != null &&
                    fp.parsed.rustc !== latestRustc.hash &&
                    now - fp.mtime > ONE_HOUR_MS
                ) {
                    if (removeDir(full, stats, 'removedBuild')) continue;
                }
                // `run-build-script` fingerprints have path=0 and can validly coexist across crate versions.
                if (!fp.parsed?.path) {
                    remaining += 1;
                    continue;
                }
                const key = [
                    fp.marker,
                    fp.parsed.path,
                    fp.parsed?.features ?? '',
                    fp.parsed?.target ?? '',
                    fp.parsed?.profile ?? '',
                ].join('|');
                const list = buckets.get(key) ?? [];
                list.push({ full, mtime: fp.mtime });
                buckets.set(key, list);
            }

            for (const list of buckets.values()) {
                list.sort((a, b) => b.mtime - a.mtime);
                const newest = list[0]?.mtime ?? 0;
                remaining += Math.min(1, list.length);
                for (const stale of list.slice(1)) {
                    // Only prune older duplicates created more than 24h before the newest active build,
                    // preserving same-build host/target or transitive-dep feature variants.
                    if (newest - stale.mtime > ONE_DAY_MS) {
                        if (!removeDir(stale.full, stats, 'removedBuild')) remaining += 1;
                    } else {
                        remaining += 1;
                    }
                }
            }

            if (remaining === 0) {
                try {
                    rmSync(pkgDir, { recursive: true, force: true });
                } catch {}
            }
        }
    }

    if (existsSync(incrementalRoot)) {
        const wsCrates = workspaceCrateNames(root);
        const wsGroups = new Map();
        const testGroups = new Map();

        for (const entry of readdirSync(incrementalRoot, { withFileTypes: true })) {
            if (!entry.isDirectory()) continue;
            const split = entry.name.lastIndexOf('-');
            if (split <= 0) continue;
            const crate = entry.name.slice(0, split);
            const full = join(incrementalRoot, entry.name);
            const item = { full, mtime: newestMtime(full) };
            const groups = wsCrates.has(crate) ? wsGroups : testGroups;
            const list = groups.get(crate) ?? [];
            list.push(item);
            groups.set(crate, list);
        }

        // Keep up to 2 incremental hashes per workspace crate so `cargo check` and `cargo test` both stay warm.
        for (const [groups, keep] of [
            [wsGroups, 2],
            [testGroups, limits.keepPerTestSuite],
        ]) {
            for (const list of groups.values()) {
                list.sort((a, b) => b.mtime - a.mtime);
                for (const stale of list.slice(keep)) {
                    removeDir(stale.full, stats, 'removedIncremental');
                }
            }
        }
    }

    const legacyDeps = join(debugDir, 'deps');
    if (existsSync(legacyDeps)) {
        for (const entry of readdirSync(legacyDeps, { withFileTypes: true })) {
            if (!entry.isFile()) continue;
            if (!entry.name.endsWith('.exe') && !entry.name.endsWith('.pdb')) continue;
            const full = join(legacyDeps, entry.name);
            try {
                const st = statSync(full);
                if (now - st.mtimeMs > TEN_MINUTES_MS) {
                    rmSync(full, { force: true });
                    stats.removedBuild += 1;
                    stats.freedBytes += st.size;
                }
            } catch {}
        }
    }

    for (const tempName of ['tmp', 'cargo-temp']) {
        const tempDir = join(targetDir, tempName);
        if (!existsSync(tempDir)) continue;
        for (const entry of readdirSync(tempDir, { withFileTypes: true })) {
            const full = join(tempDir, entry.name);
            try {
                if (now - statSync(full).mtimeMs > ONE_HOUR_MS) {
                    const bytes = entry.isDirectory() ? dirBytes(full) : statSync(full).size;
                    rmSync(full, { recursive: true, force: true });
                    stats.freedBytes += bytes;
                }
            } catch {}
        }
    }
}

// Every feature or lockfile change adds another copy of each dependency, and Cargo never removes
// the old ones. Keeps the newest builds of each workspace crate and everything they were built from.
function removeUnusedBuilds(root, targetDir, stats) {
    const buildRoot = join(targetDir, 'debug', 'build');
    if (!existsSync(buildRoot)) return;
    const workspace = workspaceCrateNames(root);
    const byHash = new Map();
    const roots = new Map();
    const all = [];

    for (const pkg of readdirSync(buildRoot, { withFileTypes: true })) {
        if (!pkg.isDirectory()) continue;
        for (const hash of readdirSync(join(buildRoot, pkg.name), { withFileTypes: true })) {
            if (!hash.isDirectory()) continue;
            const full = join(buildRoot, pkg.name, hash.name);
            const fp = readFingerprint(full);
            if (!fp) continue;
            const item = { full, mtime: fp.mtime, deps: (fp.parsed.deps ?? []).map((dep) => String(dep[3])) };
            all.push(item);
            try {
                const hex = readFileSync(join(full, 'fingerprint', fp.marker.slice(0, -'.json'.length)), 'utf8');
                byHash.set(Buffer.from(hex.trim(), 'hex').readBigUInt64LE().toString(), item);
            } catch {}
            if (workspace.has(pkg.name.replaceAll('-', '_'))) {
                const key = `${pkg.name}|${fp.marker}`;
                roots.set(key, [...(roots.get(key) ?? []), item]);
            }
        }
    }

    const used = new Set();
    const queue = [...roots.values()].flatMap((list) =>
        list.sort((a, b) => b.mtime - a.mtime).slice(0, KEEP_PER_WORKSPACE_TARGET),
    );
    while (queue.length > 0) {
        const item = queue.pop();
        if (used.has(item)) continue;
        used.add(item);
        for (const dep of item.deps) {
            if (byHash.has(dep)) queue.push(byHash.get(dep));
        }
    }

    const unused = all.filter((item) => !used.has(item));
    for (const [index, item] of unused.entries()) {
        // Another session may start compiling during a long cleanup.
        if (index % 200 === 0 && isTargetTestsBusy()) return;
        removeDir(item.full, stats, 'removedBuild');
    }
}

export function pruneTargetTests(root = process.cwd(), { quiet = false } = {}) {
    const targetDir = resolve(root, 'target-tests');
    if (!existsSync(targetDir)) return { skipped: true, reason: 'missing' };
    if (isTargetTestsBusy()) return { skipped: true, reason: 'busy' };

    const stats = { removedBuild: 0, removedIncremental: 0, freedBytes: 0 };
    prunePass(root, targetDir, { keepPerTestSuite: DEFAULT_KEEP_PER_TEST_SUITE }, stats);

    const maxBytes = DEFAULT_MAX_GB * 1024 * 1024 * 1024;
    const debugDir = join(targetDir, 'debug');
    if (dirBytes(debugDir) > maxBytes) removeUnusedBuilds(root, targetDir, stats);
    if (dirBytes(debugDir) > maxBytes) {
        prunePass(root, targetDir, { keepPerTestSuite: 1 }, stats);
    }

    if (!quiet && (stats.removedBuild > 0 || stats.removedIncremental > 0)) {
        const mb = (stats.freedBytes / (1024 * 1024)).toFixed(1);
        console.log(
            `Pruned stale target-tests cache: ${stats.removedBuild} build item(s), ${stats.removedIncremental} incremental dir(s) (~${mb} MB freed).`,
        );
    }
    return { skipped: false, ...stats };
}

if (resolve(process.argv[1] || '') === fileURLToPath(import.meta.url)) {
    const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
    const result = pruneTargetTests(root);
    if (result.skipped && result.reason === 'busy') {
        console.log('Skipped target-tests prune: Cargo/rustc is currently active.');
    }
}
