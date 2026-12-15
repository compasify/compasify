import { existsSync, readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { expect, it } from 'vite-plus/test';
import { makeGate } from '../testCasesBridge';

// Exercise the actual first-party CPK panel against the host protocol. This is a
// fixed repository asset, not an evaluator for uploaded apps or a browser test.
const removed = !existsSync('crates/test-cases') && !readFileSync('Cargo.toml', 'utf8').includes('"crates/test-cases"');
const panelTest = it.skipIf(removed);
const asset = removed ? '' : readFileSync('crates/test-cases/ui/dist/panel.js', 'utf8');
const host = 'https://pm.example.test';
const origin = 'https://panels.example.test';
const row = { id: 7, title: 'Kiểm tra lịch', status: 'untested' };
const page = { cases: [row], next: null };

class ElementStub {
    children: ElementStub[] = [];
    textContent = '';
    value = '';
    disabled = false;
    handlers = new Map<string, () => void>();
    constructor(readonly tag: string) {}
    append(...nodes: ElementStub[]) {
        this.children.push(...nodes);
    }
    replaceChildren(...nodes: ElementStub[]) {
        this.children = nodes;
    }
    addEventListener(name: string, handler: () => void) {
        this.handlers.set(name, handler);
    }
    setAttribute() {}
    all(): ElementStub[] {
        return [this, ...this.children.flatMap((node) => node.all())];
    }
    field(tag: string, label?: string) {
        const node = this.all().find((n) => n.tag === tag && (label === undefined || n.textContent === label));
        if (!node) throw new Error('Missing panel element: ' + tag);
        return node;
    }
    click(label: string) {
        const press = this.field('button', label).handlers.get('click');
        if (!press) throw new Error('Missing action: ' + label);
        press();
    }
}

function mount(edit: boolean, locale: 'vi' | 'en') {
    const nonce = 'd071f89e-8274-40c3-a6f2-562eaaae373c';
    const frame = {} as Window;
    const gate = makeGate(frame, origin, nonce, edit);
    const root = new ElementStub('root');
    const doc = { className: '', lang: '' };
    const requests: MessageEvent[] = [];
    const parent = {
        postMessage(data: unknown, destination: string) {
            expect(destination).toBe(host);
            // Transfer only JSON values into the host realm, as a browser would
            // for this protocol. No shared references to the panel's objects.
            const payload: unknown = JSON.parse(JSON.stringify(data));
            requests.push({ data: payload, source: frame, origin } as MessageEvent);
        },
    };
    const dispatch = new Map<string, (event: unknown) => void>();
    let timeout: (() => void) | undefined;
    runInNewContext(asset, {
        window: {
            parent,
            scrollTo() {},
            addEventListener: dispatch.set.bind(dispatch),
            setTimeout(handler: () => void) {
                timeout = handler;
                return 1;
            },
            clearTimeout() {
                timeout = undefined;
            },
        },
        document: {
            documentElement: doc,
            getElementById: (id: string) => (id === 'app' ? root : null),
            querySelector: (s: string) => (s === 'meta[name="compasify-parent"]' ? { content: host } : null),
            createElement: (tag: string) => new ElementStub(tag),
        },
        location: { origin },
        URL,
        TextEncoder,
    });
    const send = (data: unknown) => dispatch.get('message')?.({ data, source: parent, origin: host });
    send({ type: 'cases/init', nonce, locale, edit, theme: 'light' });
    expect(doc.lang).toBe(locale);
    function receive() {
        expect(requests).toHaveLength(1);
        const event = requests.shift();
        if (!event) throw new Error('Missing panel message');
        return gate.receive(event, 1000);
    }
    return {
        root,
        doc,
        receive,
        requests,
        reply: (data: unknown) => send(gate.complete(data)),
        dark: () => send({ type: 'cases/theme', nonce, theme: 'dark' }),
        expire: () => timeout?.(),
    };
}

panelTest('keeps the reviewed panel source and the asset included in the package byte-identical', () => {
    expect(asset).toBe(readFileSync('crates/test-cases/ui/panel.js', 'utf8'));
});

panelTest('round-trips list, create and result through the actual panel and the host gate', () => {
    const { receive, reply, root, dark, doc, requests } = mount(true, 'vi');
    expect(receive()).toEqual({ kind: 'list' });
    reply({ cases: [], next: null });
    const input = root.field('input');
    input.value = '  ' + row.title + '  ';
    root.click('Thêm');
    expect(receive()).toEqual({ kind: 'create', title: row.title });
    expect(root.field('fieldset').disabled).toBe(true);
    reply(page);
    expect(input.value).toBe('');
    expect(root.field('strong').textContent).toBe(row.title);
    root.field('textarea').value = 'Đúng thứ tự';
    root.click('Đạt');
    expect(receive()).toEqual({ kind: 'run', id: 7, result: 'passed', note: 'Đúng thứ tự' });
    reply({ cases: [{ ...row, status: 'passed' }], next: null });
    expect(root.field('span').textContent).toBe('Đạt');
    dark();
    expect(doc.className).toBe('dark');
    expect(requests).toHaveLength(0);
});

panelTest('keeps read-only pages scoped to the acknowledged cursor on both navigation paths', () => {
    const { receive, reply, root } = mount(false, 'en');
    expect(receive()).toEqual({ kind: 'list' });
    reply({ ...page, next: 'page-two' });
    root.click('Next page');
    expect(receive()).toEqual({ kind: 'list', cursor: 'page-two' });
    reply({ cases: [{ ...row, id: 8, title: 'Second' }], next: null });
    expect(root.field('strong').textContent).toBe('Second');
    expect(root.all().some((n) => ['input', 'textarea', 'details'].includes(n.tag))).toBe(false);
    root.click('First page');
    expect(receive()).toEqual({ kind: 'list' });
    reply(page);
    expect(root.field('strong').textContent).toBe(row.title);
    expect(root.all().filter((n) => n.tag === 'button')).toHaveLength(0);
});

panelTest('does not retry an unacknowledged edit or hand its message to a newly mounted channel', () => {
    const { receive, reply, root, expire, requests } = mount(true, 'en');
    expect(receive()).toEqual({ kind: 'list' });
    reply(page);
    root.click('Blocked');
    expect(requests).toHaveLength(1);
    const next = makeGate({} as Window, origin, 'f3dc81fd-7710-4a22-902f-ddab5b55d997', false);
    expect(next.receive(requests[0], 1001)).toBeNull();
    expect(receive()).toEqual({ kind: 'run', id: 7, result: 'blocked', note: '' });
    expire();
    expect(root.field('p').textContent).toContain('No confirmation');
    expect(root.field('fieldset').disabled).toBe(true);
    expect(requests).toHaveLength(0);
});
