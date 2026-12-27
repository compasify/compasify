import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const base = new URL('../public/build/wasm/', import.meta.url);
const { hash } = JSON.parse(readFileSync(new URL('manifest.json', base), 'utf8'));
assert.match(hash, /^[a-f0-9]{64}$/);
const wasm = await import(new URL(`${hash}/compasify_wasm.js`, base).href);
wasm.initSync({ module: readFileSync(new URL(`${hash}/compasify_wasm_bg.wasm`, base)) });
assert.equal(typeof wasm.explain_date, 'function');
assert.equal(typeof wasm.level_resources, 'function');

// One working day, with a lunch break. Moving Friday's start to Monday must skip the weekend.
const start = '2026-10-23T08:00';
const monday = '2026-10-26T08:00';
const shift = {
    working: [
        { from: '08:00', to: '12:00' },
        { from: '13:00', to: '17:00' },
    ],
};
const week = {
    sunday: 'non_working',
    monday: shift,
    tuesday: shift,
    wednesday: shift,
    thursday: shift,
    friday: shift,
    saturday: 'non_working',
};
const project = {
    format_version: 1,
    info: { name: 'Smoke', title: '', subject: '', author: '', manager: '', company: '', category: '' },
    anchor: { from_start: start },
    current_date: start,
    calendar: 1,
    options: {
        factors: { minutes_per_day: 480, minutes_per_week: 2400, days_per_month: 20 },
        default_start_time: '08:00',
        default_finish_time: '17:00',
        default_duration_unit: 'day',
        default_work_unit: 'hour',
        default_task_type: 'fixed_units',
        new_tasks_effort_driven: false,
        new_tasks_estimated: false,
        week_start_day: 'monday',
        honor_constraints: true,
        critical_slack_limit_days: 0,
        multiple_critical_paths: false,
    },
    calendars: [{ uid: 1, name: 'Standard', kind: { base: { week } }, work_weeks: [], exceptions: [], extras: [] }],
    tasks: [
        {
            uid: 7,
            name: 'Review',
            is_null: false,
            outline_level: 1,
            duration: { minutes: 480, unit: 'day', basis: 'working', estimated: false },
            work: 0,
            task_type: 'fixed_units',
            effort_driven: false,
            milestone: false,
            constraint: { type: 'as_soon_as_possible' },
            ignore_resource_calendar: false,
            priority: 500,
            progress: {
                percent_complete: 0,
                percent_work_complete: 0,
                physical_percent_complete: 0,
                actual_duration: 0,
                remaining_duration: 480,
                actual_work: 0,
                remaining_work: 0,
            },
            predecessors: [],
            notes: '',
            mode: 'auto',
            active: true,
            recurring: false,
            baselines: {},
            extras: [],
        },
    ],
    resources: [],
    assignments: [],
    extras: [],
};

const original = JSON.stringify(project);
const scheduled = JSON.parse(wasm.schedule(original));
assert.equal(scheduled.tasks[7].start, start);
assert.equal(scheduled.tasks[7].finish, '2026-10-23T17:00');

project.tasks[0].constraint = { type: 'must_start_on', date: monday };
const preview = JSON.parse(wasm.what_if(original, JSON.stringify(project)));
assert.equal(preview.changes.length, 1);
assert.equal(preview.changes[0].task, 7);
assert.equal(preview.changes[0].before.start, start);
assert.equal(preview.changes[0].after.start, monday);
assert.equal(preview.schedule.tasks[7].finish, '2026-10-26T17:00');

const design = await import(new URL(`${hash}/compasify_design_wasm.js`, base).href);
design.initSync({ module: readFileSync(new URL(`${hash}/compasify_design_wasm_bg.wasm`, base)) });
const designer = new design.Designer();
const font = new URL('../public/fonts/design/', import.meta.url);
const inter = JSON.parse(readFileSync(new URL('fonts.json', font), 'utf8')).find(({ family }) => family === 'Inter');
designer.add_font('Inter', 400, false, readFileSync(new URL(inter.files[0].file, font)));
const empty = JSON.stringify({ width: 800, height: 600, pages: [{ id: 'p1', elements: [] }] });
const added = designer.apply(
    empty,
    JSON.stringify([{ op: 'add', page: 'p1', elements: [{ type: 'text', text: 'Xin chào' }] }]),
    'x',
);
const [text] = JSON.parse(added).pages[0].elements;
assert.equal(text.id, 'x1');
assert.ok(text.w > 50 && text.h > 20);
assert.match(designer.element(JSON.stringify(text), 'x', '', true), /<path/);
assert.equal(JSON.parse(design.difference(added, empty))[0].op, 'remove');
