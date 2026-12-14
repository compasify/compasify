import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { syncBuiltinESMExports } from 'node:module';
import fs from 'node:fs';
import cp from 'node:child_process';
import { setImmediate } from 'node:timers/promises';

test('backend snapshots and manual refresh', async (t) => {
    const original = process.argv[2];
    const active = new Set();
    const copies = [];
    let builds = 0,
        notify,
        published = 0,
        fails = false,
        cached = true;
    const run = (mode, id) => {
        process.argv[2] = mode;
        return import(`./dev-backend.mjs?test=${id}`);
    };
    const listeners = ['SIGTERM', 'SIGINT'].map((signal) => [signal, process.listeners(signal)]);
    t.after(() => {
        for (const [signal, before] of listeners) {
            for (const fn of process.listeners(signal)) if (!before.includes(fn)) process.off(signal, fn);
        }
        process.argv[2] = original;
        t.mock.restoreAll();
        syncBuiltinESMExports();
    });
    t.mock.method(fs, 'mkdirSync', () => {});
    t.mock.method(fs, 'existsSync', () => cached);
    t.mock.method(fs, 'copyFileSync', (_, dest) => copies.push(dest));
    t.mock.method(fs, 'watchFile', (_, options, callback) => {
        notify = callback;
    });
    t.mock.method(fs, 'unwatchFile', () => {});
    t.mock.method(fs, 'writeFileSync', () => {
        published++;
    });
    t.mock.method(cp, 'execFileSync', (cmd, args) => {
        assert.equal(cmd, 'cargo');
        assert.deepEqual(args, ['build', '--target-dir', 'target', '--bin', 'compasify']);
        builds++;
        if (fails) throw Error('compile failed');
    });
    t.mock.method(cp, 'spawn', (exe, args) => {
        const child = Object.assign(new EventEmitter(), { pid: 1, signalCode: null, exitCode: null, exe, args });
        child.kill = () => {
            active.delete(child);
            child.emit('exit', 0);
        };
        active.add(child);
        return child;
    });
    syncBuiltinESMExports();
    await run('full', 1);
    assert.equal(builds, 0);
    assert.deepEqual(
        [...active].map((c) => c.args),
        [[], ['queue:work'], ['reverb:start'], ['schedule:work']],
    );
    assert.ok([...active].every((c) => c.exe === copies[0]));
    fails = true;
    await assert.rejects(run('refresh', 2), /compile failed/);
    assert.equal(published, 0);
    assert.equal(active.size, 4);
    fails = false;
    await run('refresh', 3);
    assert.equal(published, 1);
    notify({ nlink: 1, mtimeMs: 2 }, { mtimeMs: 1 });
    await setImmediate();
    assert.equal(active.size, 4);
    assert.notEqual(copies[0], copies[1]);
    assert.ok([...active].every((c) => c.exe === copies[1]));
    await process.listeners('SIGTERM').at(-1)();
    assert.equal(active.size, 0);
    cached = false;
    await run('default', 4);
    assert.equal(builds, 3);
    assert.equal(active.size, 2);
    await process.listeners('SIGTERM').at(-1)();
});
