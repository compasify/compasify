// This signed asset is served only in the isolated Test Cases frame. It never
// receives a host credential or chooses the issue that an operation targets.
(() => {
    'use strict';
    const root = document.getElementById('app');
    const host = document.querySelector('meta[name="compasify-parent"]')?.content;
    if (!root || !host || window.parent === window || new URL(host).origin !== host || host === location.origin) return;

    let channel;
    let sequence = 0;
    let pending;
    let timeout;
    let vi = false;
    let editable = false;
    const t = (en, vn) => (vi ? vn : en);
    const size = (text) => new TextEncoder().encode(text).length;
    const element = (tag, text) => {
        const node = document.createElement(tag);
        if (text !== undefined) node.textContent = text;
        return node;
    };
    const action = (label, handler) => {
        const node = element('button', label);
        node.type = 'button';
        node.addEventListener('click', handler);
        return node;
    };
    const alert = element('p');
    alert.setAttribute('role', 'status');
    alert.setAttribute('aria-live', 'polite');
    const panel = element('fieldset');
    const list = element('div');

    function ask(command) {
        if (pending) return;
        pending = command.kind;
        panel.disabled = true;
        alert.textContent = pending === 'list' ? t('Loading…', 'Đang tải…') : t('Saving…', 'Đang lưu…');
        sequence++;
        window.parent.postMessage({ type: 'cases/request', nonce: channel, id: sequence, command }, host);
        timeout = window.setTimeout(() => {
            alert.textContent = t(
                'No confirmation. Reopen the issue and check before retrying.',
                'Chưa nhận xác nhận. Mở lại công việc và kiểm tra trước khi thử lại.',
            );
        }, 15000);
    }
    function addForm() {
        const group = element('div');
        const title = element('input');
        title.type = 'text';
        title.maxLength = 200;
        title.autocomplete = 'off';
        title.placeholder = t('New test case', 'Ca kiểm thử mới');
        title.setAttribute('aria-label', title.placeholder);
        title.addEventListener('input', () => title.setCustomValidity(''));
        const submit = () => {
            const value = title.value.trim();
            if (!value || size(value) > 200) {
                title.setCustomValidity(t('Enter a title up to 200 UTF-8 bytes.', 'Nhập tên tối đa 200 byte UTF-8.'));
                title.reportValidity();
                return;
            }
            ask({ kind: 'create', title: value });
        };
        title.addEventListener('keydown', (event) => {
            if (event.key === 'Enter' && !event.isComposing) submit();
        });
        group.append(title, action(t('Add', 'Thêm'), submit));
        panel.append(group);
        return title;
    }
    function resultLabel(status) {
        return {
            untested: t('Not run', 'Chưa chạy test'),
            passed: t('Passed', 'Đạt'),
            failed: t('Failed', 'Không đạt'),
            blocked: t('Blocked', 'Bị chặn'),
        }[status];
    }
    function renderCase(row) {
        const card = element('article');
        const title = element('strong', row.title);
        const badge = element('span', resultLabel(row.status));
        badge.className = row.status;
        card.append(title, badge);
        if (editable) {
            const entry = element('details');
            const summary = element('summary', t('Record a run', 'Ghi kết quả chạy'));
            const note = element('textarea');
            note.rows = 2;
            note.maxLength = 1000;
            note.placeholder = t('Optional note', 'Ghi chú (không bắt buộc)');
            note.setAttribute('aria-label', note.placeholder);
            note.addEventListener('input', () => note.setCustomValidity(''));
            const buttons = element('div');
            for (const result of ['passed', 'failed', 'blocked']) {
                buttons.append(
                    action(resultLabel(result), () => {
                        if (size(note.value) > 1000) {
                            note.setCustomValidity(t('Use up to 1,000 UTF-8 bytes.', 'Dùng tối đa 1.000 byte UTF-8.'));
                            note.reportValidity();
                            return;
                        }
                        ask({ kind: 'run', id: row.id, result, note: note.value });
                    }),
                );
            }
            entry.append(summary, note, buttons);
            card.append(entry);
        }
        return card;
    }

    let draft;
    let page = 1;
    function render(data) {
        const cases = data.cases;
        const wasWrite = pending !== 'list';
        if (wasWrite) page = 1;
        if (pending === 'create') draft.value = '';
        pending = undefined;
        window.clearTimeout(timeout);
        panel.disabled = false;
        alert.textContent = wasWrite ? t('Saved.', 'Đã lưu.') : t('Page ', 'Trang ') + page;
        list.replaceChildren();
        if (!cases.length) list.append(element('p', t('No test cases yet.', 'Chưa có ca kiểm thử.')));
        for (const row of cases) list.append(renderCase(row));
        const controls = element('nav');
        if (page > 1)
            controls.append(
                action(t('First page', 'Trang đầu'), () => {
                    page = 1;
                    ask({ kind: 'list' });
                }),
            );
        if (data.next)
            controls.append(
                action(t('Next page', 'Trang sau'), () => {
                    page++;
                    ask({ kind: 'list', cursor: data.next });
                }),
            );
        list.append(controls);
        window.scrollTo(0, 0);
    }
    window.addEventListener('message', (event) => {
        if (event.origin !== host || event.source !== window.parent) return;
        const data = event.data;
        if (!data || typeof data !== 'object' || Array.isArray(data)) return;
        const theme = data.theme === 'dark' || data.theme === 'light';
        if (
            data.type === 'cases/init' &&
            !channel &&
            theme &&
            typeof data.nonce === 'string' &&
            /^[a-f0-9-]{36}$/.test(data.nonce) &&
            typeof data.edit === 'boolean' &&
            ['en', 'vi'].includes(data.locale)
        ) {
            channel = data.nonce;
            vi = data.locale === 'vi';
            editable = data.edit;
            document.documentElement.lang = data.locale;
            document.documentElement.className = data.theme;
            if (editable) draft = addForm();
            else panel.append(element('p', t('Read only', 'Chỉ đọc')));
            panel.append(list);
            root.replaceChildren(alert, panel);
            ask({ kind: 'list' });
            return;
        }
        if (!channel || data.nonce !== channel) return;
        if (data.type === 'cases/theme' && theme) document.documentElement.className = data.theme;
        if (
            data.type === 'cases/page' &&
            pending &&
            sequence === data.id &&
            data.page &&
            Array.isArray(data.page.cases) &&
            data.page.cases.length <= 20 &&
            (data.page.next === null || (typeof data.page.next === 'string' && size(data.page.next) <= 2048)) &&
            data.page.cases.every(
                (row) =>
                    row &&
                    Number.isSafeInteger(row.id) &&
                    row.id > 0 &&
                    typeof row.title === 'string' &&
                    size(row.title) <= 200 &&
                    ['untested', 'passed', 'failed', 'blocked'].includes(row.status),
            )
        )
            render(data.page);
    });
})();
