import { DEFAULT_SIZE, newId, type ShapeKind, type WhiteboardColor, type WhiteboardElement } from './elements';
import { emptyCells, tableFields } from './table';

/** Vietnamese first, then English. Kept beside the layout, as it is content that people change on the board. */
type Text = readonly [vi: string, en: string];

export const TEMPLATE_CATEGORIES = ['brainstorm', 'planning', 'agile', 'diagram', 'team'] as const;
export type TemplateCategory = (typeof TEMPLATE_CATEGORIES)[number];

export interface BoardTemplate {
    id: string;
    category: TemplateCategory;
    name: Text;
    hint: Text;
    build: (draft: Draft) => void;
}

/** Collects the elements of a template. */
class Draft {
    readonly elements: WhiteboardElement[] = [];
    constructor(private readonly vietnamese: boolean) {}

    say(text: Text | string) {
        return typeof text === 'string' ? text : text[this.vietnamese ? 0 : 1];
    }
    add(
        type: Exclude<WhiteboardElement['type'], 'connector' | 'draw' | 'image'>,
        values: Partial<WhiteboardElement>,
    ): string {
        const el = { id: newId(type), type, x: 0, y: 0, ...DEFAULT_SIZE[type], z: this.elements.length, ...values };
        this.elements.push(el);
        return el.id;
    }
    title(text: Text, x = 0, y = -80) {
        this.add('text', { x, y, w: 760, h: 53, text: this.say(text), size: 'xl', bold: true });
    }
    label(text: Text, x: number, y: number, w = 200, values: Partial<WhiteboardElement> = {}) {
        this.add('text', { x, y, w, h: 30, text: this.say(text), bold: true, align: 'center', ...values });
    }
    section(text: Text, color: WhiteboardColor, x: number, y: number, w: number, h: number) {
        this.add('section', { text: this.say(text), color, x, y, w, h });
    }
    note(x: number, y: number, color: WhiteboardColor, text: Text | '' = '', w = 180, h = 140) {
        return this.add('sticky', { x, y, w, h, color, text: this.say(text) });
    }
    shape(shape: ShapeKind, text: Text | '', color: WhiteboardColor, x: number, y: number, w = 160, h = 90) {
        return this.add('shape', { shape, text: this.say(text), color, x, y, w, h });
    }
    link(from: string, to: string, text?: Text, values: Partial<WhiteboardElement> = {}) {
        this.elements.push({
            id: newId('connector'),
            type: 'connector',
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            from,
            to,
            ...(text && { text: this.say(text) }),
            ...values,
        });
    }
    line(x1: number, y1: number, x2: number, y2: number, values: Partial<WhiteboardElement> = {}) {
        this.link('', '', undefined, {
            from: undefined,
            to: undefined,
            start: { x: x1, y: y1 },
            end: { x: x2, y: y2 },
            ...values,
        });
    }
    /** A section for every heading, side by side, with empty notes to start from. */
    columns(heads: [Text, WhiteboardColor][], { w = 430, h = 480, notes = 2, y = 0 } = {}) {
        const across = Math.max(1, Math.floor((w - 48 + 20) / 200));
        heads.forEach(([text, color], i) => {
            const x = i * (w + 30);
            this.section(text, color, x, y, w, h);
            for (let n = 0; n < notes; n++) {
                this.note(x + 24 + (n % across) * 200, y + 64 + Math.floor(n / across) * 160, color);
            }
        });
    }
    /** Four quarters with what each side stands for. */
    quarters(names: [Text, WhiteboardColor][], axes?: { up: [Text, Text]; across: [Text, Text] }) {
        const [w, h] = [430, 340];
        names.forEach(([text, color], i) => {
            const [x, y] = [(i % 2) * (w + 20), Math.floor(i / 2) * (h + 20)];
            this.section(text, color, x, y, w, h);
            this.note(x + 24, y + 64, color);
        });
        if (!axes) return;
        const [right, bottom] = [w * 2 + 20, h * 2 + 20];
        this.line(-24, bottom, -24, 0);
        this.line(0, bottom + 24, right, bottom + 24);
        this.label(axes.up[0], -210, h - 170, 170, { align: 'right' });
        this.label(axes.up[1], -210, bottom - 170, 170, { align: 'right' });
        this.label(axes.across[0], w / 2 - 100, bottom + 40);
        this.label(axes.across[1], w + 20 + w / 2 - 100, bottom + 40);
    }
    table(rows: (Text | '')[][], x = 0, y = 0, width = 170, height = 48) {
        const cells = rows.map((row) => row.map((cell) => this.say(cell)));
        this.add('table', { x, y, head: true, ...tableFields(cells, width, height) });
    }
}

const blank = (count: number): ''[] => Array.from({ length: count }, () => '' as const);

export const TEMPLATES: BoardTemplate[] = [
    {
        id: 'brainstorm',
        category: 'brainstorm',
        name: ['Lên ý tưởng', 'Brainstorm'],
        hint: ['Ý tưởng, câu hỏi và việc tiếp theo', 'Ideas, questions, and next steps'],
        build: (d) =>
            d.columns([
                [['Ý tưởng', 'Ideas'], 'yellow'],
                [['Câu hỏi', 'Questions'], 'purple'],
                [['Việc tiếp theo', 'Next steps'], 'green'],
            ]),
    },
    {
        id: 'mind-map',
        category: 'brainstorm',
        name: ['Sơ đồ tư duy', 'Mind map'],
        hint: ['Một chủ đề tỏa ra nhiều nhánh', 'One topic that branches out'],
        build: (d) => {
            const topic = d.shape('ellipse', ['Chủ đề chính', 'Main topic'], 'purple', 420, 250, 220, 110);
            const branches: [Text, WhiteboardColor, number, number][] = [
                [['Nhánh 1', 'Branch 1'], 'blue', 780, 80],
                [['Nhánh 2', 'Branch 2'], 'green', 780, 430],
                [['Nhánh 3', 'Branch 3'], 'orange', 100, 80],
                [['Nhánh 4', 'Branch 4'], 'pink', 100, 430],
            ];
            for (const [text, color, x, y] of branches) {
                const branch = d.shape('rect', text, color, x, y, 180, 64);
                d.link(topic, branch, undefined, { arrows: 'none', color });
                for (const step of [-55, 55]) {
                    const leaf = d.shape(
                        'rect',
                        ['Ý nhỏ', 'Detail'],
                        color,
                        x + (x > 400 ? 270 : -210),
                        y + step,
                        140,
                        48,
                    );
                    d.link(branch, leaf, undefined, { arrows: 'none', color });
                }
            }
        },
    },
    {
        id: 'crazy-eights',
        category: 'brainstorm',
        name: ['8 ý tưởng trong 8 phút', 'Crazy eights'],
        hint: ['Mỗi phút phác một ý tưởng', 'Sketch one idea a minute'],
        build: (d) => {
            d.title(['8 ý tưởng trong 8 phút', 'Eight ideas in eight minutes']);
            for (let i = 0; i < 8; i++) {
                d.section(
                    [`Phút ${i + 1}`, `Minute ${i + 1}`],
                    'gray',
                    (i % 4) * 320,
                    Math.floor(i / 4) * 260,
                    300,
                    240,
                );
            }
        },
    },
    {
        id: 'brainwriting',
        category: 'brainstorm',
        name: ['Viết ý tưởng nối tiếp', 'Brainwriting'],
        hint: ['Mỗi người viết, người sau phát triển thêm', 'Everyone writes, then builds on others'],
        build: (d) => {
            const heads: Text[] = [
                ['Vòng 1', 'Round 1'],
                ['Vòng 2', 'Round 2'],
                ['Vòng 3', 'Round 3'],
            ];
            heads.forEach((head, i) => d.label(head, 200 + i * 210, 0, 180));
            for (let row = 0; row < 4; row++) {
                d.label([`Người ${row + 1}`, `Person ${row + 1}`], 0, 100 + row * 160, 170, { align: 'right' });
                heads.forEach((_, i) =>
                    d.note(200 + i * 210, 44 + row * 160, (['yellow', 'orange', 'green'] as const)[i]),
                );
            }
        },
    },
    {
        id: 'concept-map',
        category: 'brainstorm',
        name: ['Bản đồ khái niệm', 'Concept map'],
        hint: ['Các khái niệm và quan hệ giữa chúng', 'Concepts and how they relate'],
        build: (d) => {
            const main = d.shape('ellipse', ['Khái niệm chính', 'Main concept'], 'blue', 300, 0, 200, 100);
            const a = d.shape('ellipse', ['Khái niệm A', 'Concept A'], 'green', 0, 220, 180, 90);
            const b = d.shape('ellipse', ['Khái niệm B', 'Concept B'], 'orange', 310, 260, 180, 90);
            const c = d.shape('ellipse', ['Khái niệm C', 'Concept C'], 'pink', 620, 220, 180, 90);
            d.link(main, a, ['gồm', 'includes']);
            d.link(main, b, ['cần', 'needs']);
            d.link(main, c, ['dẫn tới', 'leads to']);
            d.link(a, b, ['hỗ trợ', 'supports']);
        },
    },
    {
        id: 'affinity',
        category: 'brainstorm',
        name: ['Gom nhóm ý tưởng', 'Affinity map'],
        hint: ['Xếp các ghi chú giống nhau thành nhóm', 'Sort similar notes into themes'],
        build: (d) => {
            d.section(['Ý tưởng chưa xếp', 'Unsorted ideas'], 'gray', 0, 0, 1280, 230);
            for (let i = 0; i < 6; i++) d.note(24 + i * 205, 64, 'yellow');
            for (let i = 0; i < 3; i++) {
                const color = (['blue', 'green', 'pink'] as const)[i];
                d.section([`Nhóm ${i + 1}`, `Theme ${i + 1}`], color, i * 430, 260, 420, 380);
            }
        },
    },
    {
        id: 'storyboard',
        category: 'brainstorm',
        name: ['Bảng phân cảnh', 'Storyboard'],
        hint: ['Kể một câu chuyện theo từng cảnh', 'Tell a story scene by scene'],
        build: (d) => {
            for (let i = 0; i < 6; i++) {
                const [x, y] = [(i % 3) * 360, Math.floor(i / 3) * 400];
                d.section([`Cảnh ${i + 1}`, `Scene ${i + 1}`], 'gray', x, y, 330, 240);
                d.note(x, y + 252, 'yellow', ['Chuyện gì xảy ra?', 'What happens?'], 330, 90);
            }
        },
    },
    {
        id: 'vision-board',
        category: 'brainstorm',
        name: ['Bảng tầm nhìn', 'Vision board'],
        hint: ['Hình dung nơi muốn đến', 'Picture where you want to be'],
        build: (d) => {
            d.shape('ellipse', ['Tầm nhìn', 'Our vision'], 'purple', 390, 210, 240, 130);
            d.section(['Điều quan trọng với chúng ta', 'What matters to us'], 'blue', 0, 0, 370, 260);
            d.section(['Một năm nữa', 'A year from now'], 'green', 650, 0, 370, 260);
            d.section(['Cảm hứng (chèn ảnh)', 'Inspiration (add images)'], 'pink', 0, 290, 370, 260);
            d.section(['Bước đầu tiên', 'First steps'], 'orange', 650, 290, 370, 260);
        },
    },
    {
        id: 'action-plan',
        category: 'planning',
        name: ['Kế hoạch hành động', 'Action plan'],
        hint: ['Việc, người phụ trách, hạn và trạng thái', 'Tasks, owners, dates, and status'],
        build: (d) => {
            d.title(['Kế hoạch hành động', 'Action plan']);
            d.table([
                [
                    ['Việc cần làm', 'Action'],
                    ['Phụ trách', 'Owner'],
                    ['Hạn', 'Due'],
                    ['Trạng thái', 'Status'],
                    ['Ghi chú', 'Notes'],
                ],
                ...Array.from({ length: 6 }, () => blank(5)),
            ]);
        },
    },
    {
        id: 'impact-effort',
        category: 'planning',
        name: ['Ma trận ưu tiên', 'Prioritization matrix'],
        hint: ['Giá trị so với công sức', 'Impact against effort'],
        build: (d) =>
            d.quarters(
                [
                    [['Làm ngay', 'Quick wins'], 'green'],
                    [['Dự án lớn', 'Big bets'], 'blue'],
                    [['Làm khi rảnh', 'Fill-ins'], 'yellow'],
                    [['Bỏ qua', 'Skip'], 'gray'],
                ],
                {
                    up: [
                        ['Giá trị cao', 'High impact'],
                        ['Giá trị thấp', 'Low impact'],
                    ],
                    across: [
                        ['Ít công sức', 'Low effort'],
                        ['Nhiều công sức', 'High effort'],
                    ],
                },
            ),
    },
    {
        id: 'eisenhower',
        category: 'planning',
        name: ['Ma trận Eisenhower', 'Eisenhower matrix'],
        hint: ['Khẩn cấp so với quan trọng', 'Urgent against important'],
        build: (d) =>
            d.quarters(
                [
                    [['Làm ngay', 'Do'], 'pink'],
                    [['Lên lịch', 'Schedule'], 'blue'],
                    [['Giao lại', 'Delegate'], 'yellow'],
                    [['Loại bỏ', 'Drop'], 'gray'],
                ],
                {
                    up: [
                        ['Quan trọng', 'Important'],
                        ['Không quan trọng', 'Not important'],
                    ],
                    across: [
                        ['Khẩn cấp', 'Urgent'],
                        ['Không khẩn cấp', 'Not urgent'],
                    ],
                },
            ),
    },
    {
        id: 'swot',
        category: 'planning',
        name: ['Phân tích SWOT', 'SWOT analysis'],
        hint: ['Điểm mạnh, điểm yếu, cơ hội, rủi ro', 'Strengths, weaknesses, opportunities, threats'],
        build: (d) =>
            d.quarters([
                [['Điểm mạnh', 'Strengths'], 'green'],
                [['Điểm yếu', 'Weaknesses'], 'pink'],
                [['Cơ hội', 'Opportunities'], 'blue'],
                [['Rủi ro', 'Threats'], 'orange'],
            ]),
    },
    {
        id: 'gap-analysis',
        category: 'planning',
        name: ['Phân tích khoảng cách', 'Gap analysis'],
        hint: ['Từ hiện tại tới mục tiêu cần gì', 'What it takes to reach the goal'],
        build: (d) =>
            d.columns(
                [
                    [['Hiện tại', 'Where we are'], 'gray'],
                    [['Khoảng cách', 'The gap'], 'orange'],
                    [['Cách thu hẹp', 'How to close it'], 'blue'],
                    [['Mục tiêu', 'Where we want to be'], 'green'],
                ],
                { w: 230, h: 520, notes: 2 },
            ),
    },
    {
        id: 'stakeholders',
        category: 'planning',
        name: ['Bản đồ các bên liên quan', 'Stakeholder map'],
        hint: ['Mức ảnh hưởng và mức quan tâm', 'Influence and interest'],
        build: (d) =>
            d.quarters(
                [
                    [['Giữ hài lòng', 'Keep satisfied'], 'yellow'],
                    [['Làm việc sát sao', 'Work closely'], 'green'],
                    [['Theo dõi', 'Keep an eye on'], 'gray'],
                    [['Thông báo đều đặn', 'Keep informed'], 'blue'],
                ],
                {
                    up: [
                        ['Ảnh hưởng lớn', 'High influence'],
                        ['Ảnh hưởng nhỏ', 'Low influence'],
                    ],
                    across: [
                        ['Ít quan tâm', 'Low interest'],
                        ['Rất quan tâm', 'High interest'],
                    ],
                },
            ),
    },
    {
        id: 'product-vision',
        category: 'planning',
        name: ['Tầm nhìn sản phẩm', 'Product vision'],
        hint: ['Người dùng, nhu cầu, sản phẩm, mục tiêu', 'Users, needs, product, and goals'],
        build: (d) => {
            d.section(['Tầm nhìn', 'Vision'], 'purple', 0, 0, 1010, 150);
            const parts: [Text, WhiteboardColor][] = [
                [['Người dùng', 'Users'], 'yellow'],
                [['Nhu cầu', 'Needs'], 'pink'],
                [['Sản phẩm', 'Product'], 'blue'],
                [['Mục tiêu', 'Business goals'], 'green'],
            ];
            d.columns(parts, { w: 230, h: 420, notes: 2, y: 180 });
        },
    },
    {
        id: 'elevator-pitch',
        category: 'planning',
        name: ['Giới thiệu trong 30 giây', 'Elevator pitch'],
        hint: ['Nói gọn sản phẩm dành cho ai và vì sao', 'Who it is for and why, in one breath'],
        build: (d) => {
            const lines: Text[] = [
                ['Dành cho…', 'For…'],
                ['đang gặp vấn đề…', 'who struggle with…'],
                ['sản phẩm của chúng tôi là…', 'our product is…'],
                ['giúp họ…', 'that helps them…'],
                ['Khác với…', 'Unlike…'],
                ['chúng tôi…', 'we…'],
            ];
            lines.forEach((text, i) => {
                d.shape('rect', text, 'blue', 0, i * 100, 280, 80);
                d.note(300, i * 100, 'yellow', '', 520, 80);
            });
        },
    },
    {
        id: 'roadmap',
        category: 'planning',
        name: ['Lộ trình theo quý', 'Quarterly roadmap'],
        hint: ['Bốn quý và các mảng công việc', 'Four quarters and the areas of work'],
        build: (d) => {
            const areas: [Text, WhiteboardColor][] = [
                [['Sản phẩm', 'Product'], 'blue'],
                [['Kỹ thuật', 'Engineering'], 'green'],
                [['Kinh doanh', 'Go to market'], 'orange'],
            ];
            for (let i = 0; i < 4; i++)
                d.shape('arrow', [`Quý ${i + 1}`, `Q${i + 1}`], 'purple', 180 + i * 300, 0, 290, 80);
            areas.forEach(([text, color], row) => {
                const y = 100 + row * 180;
                d.section(text, color, 0, y, 1390, 170);
                d.note(190 + row * 300, y + 20, color, ['Hạng mục', 'Item'], 260, 60);
                d.note(490 + row * 200, y + 92, color, ['Hạng mục', 'Item'], 260, 60);
            });
        },
    },
    {
        id: 'executive-summary',
        category: 'planning',
        name: ['Tóm tắt cho lãnh đạo', 'Executive summary'],
        hint: ['Bối cảnh, đề xuất, chi phí, quyết định', 'Context, proposal, cost, and decision'],
        build: (d) => {
            const parts: [Text, Text][] = [
                [
                    ['Bối cảnh', 'Context'],
                    ['Vấn đề là gì, ảnh hưởng tới ai?', 'What is the problem, and who does it affect?'],
                ],
                [
                    ['Đề xuất', 'Proposal'],
                    ['Chúng tôi muốn làm gì?', 'What do we want to do?'],
                ],
                [
                    ['Lợi ích và chi phí', 'Benefits and cost'],
                    ['Được gì, mất gì, mất bao lâu?', 'What do we gain, what does it take?'],
                ],
                [
                    ['Cần quyết định', 'Decision needed'],
                    ['Ai quyết định, trước ngày nào?', 'Who decides, and by when?'],
                ],
            ];
            d.title(['Tóm tắt', 'Summary']);
            parts.forEach(([head, body], i) =>
                d.add('note', {
                    x: (i % 2) * 400,
                    y: Math.floor(i / 2) * 270,
                    w: 380,
                    h: 250,
                    text: `${d.say(head)}\n${d.say(body)}`,
                }),
            );
        },
    },
    {
        id: 'retro',
        category: 'agile',
        name: ['Nhìn lại (retro)', 'Simple retrospective'],
        hint: ['Điều làm tốt, điều cần cải thiện, hành động', 'What went well, what to improve, actions'],
        build: (d) =>
            d.columns([
                [['Làm tốt', 'Went well'], 'green'],
                [['Cần cải thiện', 'To improve'], 'pink'],
                [['Hành động', 'Actions'], 'blue'],
            ]),
    },
    {
        id: 'four-ls',
        category: 'agile',
        name: ['Retro 4L', "4 L's retrospective"],
        hint: ['Thích, học được, thiếu, mong muốn', 'Liked, learned, lacked, longed for'],
        build: (d) =>
            d.quarters([
                [['Thích', 'Liked'], 'green'],
                [['Học được', 'Learned'], 'blue'],
                [['Còn thiếu', 'Lacked'], 'orange'],
                [['Mong muốn', 'Longed for'], 'purple'],
            ]),
    },
    {
        id: 'start-stop',
        category: 'agile',
        name: ['Bắt đầu, dừng, tiếp tục', 'Start, stop, continue'],
        hint: ['Nên thay đổi gì trong cách làm việc', 'What to change in how we work'],
        build: (d) =>
            d.columns([
                [['Bắt đầu làm', 'Start'], 'green'],
                [['Dừng lại', 'Stop'], 'red'],
                [['Tiếp tục', 'Continue'], 'blue'],
            ]),
    },
    {
        id: 'sailboat',
        category: 'agile',
        name: ['Retro con thuyền', 'Sailboat retrospective'],
        hint: ['Gió đẩy, mỏ neo, đá ngầm và hòn đảo', 'Wind, anchors, rocks, and the island'],
        build: (d) => {
            d.shape('triangle', '', 'orange', 520, 40, 170, 230);
            d.shape('trapezoid', ['Nhóm mình', 'Our team'], 'blue', 440, 280, 300, 90);
            d.shape('ellipse', ['Mục tiêu', 'Our goal'], 'green', 1010, 250, 260, 110);
            d.line(760, 325, 990, 312, { dash: true });
            d.section(['Gió: điều giúp ta tiến lên', 'Wind: what moves us forward'], 'teal', 0, 0, 400, 330);
            d.section(['Mỏ neo: điều kéo ta lại', 'Anchor: what holds us back'], 'gray', 0, 410, 620, 260);
            d.section(['Đá ngầm: rủi ro phía trước', 'Rocks: risks ahead'], 'red', 650, 410, 620, 260);
            d.note(24, 64, 'teal');
            d.note(24, 474, 'yellow');
            d.note(674, 474, 'pink');
        },
    },
    {
        id: 'daily-sync',
        category: 'agile',
        name: ['Họp hằng ngày', 'Daily sync'],
        hint: ['Hôm qua, hôm nay, vướng mắc', 'Yesterday, today, blockers'],
        build: (d) =>
            d.table(
                [
                    [
                        ['Thành viên', 'Person'],
                        ['Hôm qua', 'Yesterday'],
                        ['Hôm nay', 'Today'],
                        ['Vướng mắc', 'Blockers'],
                    ],
                    ...Array.from({ length: 5 }, () => blank(4)),
                ],
                0,
                0,
                220,
                64,
            ),
    },
    {
        id: 'sprint-planning',
        category: 'agile',
        name: ['Lập kế hoạch sprint', 'Sprint planning'],
        hint: ['Mục tiêu, năng lực, việc nhận vào', 'Goal, capacity, and what goes in'],
        build: (d) => {
            d.section(['Mục tiêu sprint', 'Sprint goal'], 'purple', 0, 0, 1350, 130);
            d.columns(
                [
                    [['Ứng viên', 'Candidates'], 'gray'],
                    [['Nhận vào sprint', 'In the sprint'], 'green'],
                    [['Rủi ro và phụ thuộc', 'Risks and dependencies'], 'orange'],
                ],
                { y: 160 },
            );
        },
    },
    {
        id: 'story-map',
        category: 'agile',
        name: ['Bản đồ câu chuyện người dùng', 'User story map'],
        hint: ['Hành trình ở trên, phiên bản ở dưới', 'The journey on top, releases below'],
        build: (d) => {
            for (let i = 0; i < 5; i++) {
                d.note(170 + i * 200, 0, 'blue', [`Hoạt động ${i + 1}`, `Activity ${i + 1}`], 180, 90);
            }
            const releases: Text[] = [
                ['Bản đầu tiên', 'First release'],
                ['Bản kế tiếp', 'Next release'],
                ['Sau này', 'Later'],
            ];
            releases.forEach((text, row) => {
                const y = 120 + row * 200;
                d.section(text, 'gray', 0, y, 1190, 190);
                for (let i = 0; i < 5 - row; i++)
                    d.note(170 + i * 200, y + 56, 'yellow', ['Câu chuyện', 'Story'], 180, 110);
            });
        },
    },
    {
        id: 'pi-planning',
        category: 'agile',
        name: ['Kế hoạch nhiều nhóm', 'PI planning'],
        hint: ['Mỗi hàng một nhóm, mỗi cột một sprint', 'A row for every team, a column for every sprint'],
        build: (d) => {
            for (let i = 0; i < 4; i++) d.label([`Sprint ${i + 1}`, `Sprint ${i + 1}`], 180 + i * 260, 0, 240);
            for (let row = 0; row < 3; row++) {
                const color = (['blue', 'green', 'orange'] as const)[row];
                d.section([`Nhóm ${row + 1}`, `Team ${row + 1}`], color, 0, 40 + row * 210, 1230, 200);
                for (let i = 0; i < 4; i++) d.note(210 + i * 260, 62 + row * 210, color);
            }
        },
    },
    {
        id: 'postmortem',
        category: 'agile',
        name: ['Phân tích sự cố', 'Incident postmortem'],
        hint: ['Diễn biến, nguyên nhân, cách phòng tránh', 'Timeline, causes, and prevention'],
        build: (d) => {
            const steps: Text[] = [
                ['Bắt đầu', 'Started'],
                ['Phát hiện', 'Noticed'],
                ['Xử lý', 'Responded'],
                ['Khắc phục', 'Fixed'],
            ];
            const marks = steps.map((text, i) => d.shape('rect', text, 'red', i * 350, 0, 200, 70));
            for (let i = 1; i < marks.length; i++) d.link(marks[i - 1], marks[i], ['… phút', '… min']);
            d.columns(
                [
                    [['Ảnh hưởng', 'Impact'], 'orange'],
                    [['Nguyên nhân', 'Causes'], 'pink'],
                    [['Phòng tránh', 'Prevention'], 'green'],
                ],
                { w: 400, h: 400, y: 120 },
            );
        },
    },
    {
        id: 'kanban',
        category: 'agile',
        name: ['Bảng Kanban', 'Kanban board'],
        hint: ['Cần làm, đang làm, xong', 'To do, doing, done'],
        build: (d) =>
            d.columns(
                [
                    [['Cần làm', 'To do'], 'gray'],
                    [['Đang làm', 'Doing'], 'blue'],
                    [['Đang duyệt', 'In review'], 'purple'],
                    [['Xong', 'Done'], 'green'],
                ],
                { w: 230, h: 560, notes: 2 },
            ),
    },
    {
        id: 'flow',
        category: 'diagram',
        name: ['Sơ đồ quy trình', 'Flowchart'],
        hint: ['Các bước nối với nhau', 'Steps joined by connectors'],
        build: (d) => {
            const start = d.shape('ellipse', ['Bắt đầu', 'Start'], 'green', 0, 15);
            const step = d.shape('rect', ['Bước thực hiện', 'Step'], 'blue', 240, 15);
            const decision = d.shape('diamond', ['Đạt?', 'Approved?'], 'yellow', 480, 0, 180, 120);
            const rework = d.shape('rect', ['Sửa lại', 'Fix it'], 'blue', 240, 210);
            const end = d.shape('ellipse', ['Hoàn thành', 'Done'], 'pink', 740, 15);
            d.link(start, step);
            d.link(step, decision);
            d.link(decision, end, ['Có', 'Yes']);
            d.link(decision, rework, ['Không', 'No']);
            d.link(rework, step);
        },
    },
    {
        id: 'swimlanes',
        category: 'diagram',
        name: ['Quy trình theo vai trò', 'Swimlane workflow'],
        hint: ['Ai làm bước nào', 'Who does which step'],
        build: (d) => {
            const lanes: [Text, WhiteboardColor][] = [
                [['Khách hàng', 'Customer'], 'yellow'],
                [['Hỗ trợ', 'Support'], 'blue'],
                [['Kỹ thuật', 'Engineering'], 'green'],
            ];
            lanes.forEach(([text, color], i) => d.section(text, color, 0, i * 190, 1200, 180));
            const ask = d.shape('ellipse', ['Gửi yêu cầu', 'Asks for help'], 'yellow', 180, 55, 160, 80);
            const check = d.shape('diamond', ['Tự xử lý được?', 'Can we solve it?'], 'blue', 400, 210, 200, 140);
            const fix = d.shape('rect', ['Sửa lỗi', 'Fixes it'], 'green', 660, 430, 160, 80);
            const reply = d.shape('rect', ['Trả lời', 'Replies'], 'blue', 880, 240, 160, 80);
            const done = d.shape('ellipse', ['Nhận kết quả', 'Gets an answer'], 'yellow', 880, 55, 160, 80);
            d.link(ask, check);
            d.link(check, reply, ['Có', 'Yes']);
            d.link(check, fix, ['Không', 'No']);
            d.link(fix, reply);
            d.link(reply, done);
        },
    },
    {
        id: 'org-chart',
        category: 'diagram',
        name: ['Sơ đồ tổ chức', 'Org chart'],
        hint: ['Ai báo cáo cho ai', 'Who reports to whom'],
        build: (d) => {
            const head = d.shape('rect', ['Giám đốc', 'Director'], 'purple', 390, 0, 180, 70);
            for (let i = 0; i < 3; i++) {
                const lead = d.shape(
                    'rect',
                    [`Trưởng nhóm ${i + 1}`, `Team lead ${i + 1}`],
                    'blue',
                    i * 390,
                    150,
                    180,
                    70,
                );
                d.link(head, lead, undefined, { route: 'elbow', arrows: 'none' });
                for (const side of [-1, 1]) {
                    const person = d.shape(
                        'rect',
                        ['Thành viên', 'Member'],
                        'gray',
                        i * 390 + 25 + side * 90,
                        300,
                        130,
                        60,
                    );
                    d.link(lead, person, undefined, { route: 'elbow', arrows: 'none' });
                }
            }
        },
    },
    {
        id: 'service-blueprint',
        category: 'diagram',
        name: ['Bản thiết kế dịch vụ', 'Service blueprint'],
        hint: ['Khách hàng thấy gì, phía sau làm gì', 'What customers see and what happens behind'],
        build: (d) =>
            d.table(
                [
                    ['', ['Biết tới', 'Discover'], ['Đăng ký', 'Sign up'], ['Sử dụng', 'Use'], ['Hỗ trợ', 'Get help']],
                    [['Khách hàng làm', 'Customer does'], ...blank(4)],
                    [['Khách hàng thấy', 'Customer sees'], ...blank(4)],
                    [['Phía sau', 'Behind the scenes'], ...blank(4)],
                    [['Hệ thống', 'Systems'], ...blank(4)],
                ],
                0,
                0,
                200,
                90,
            ),
    },
    {
        id: 'architecture',
        category: 'diagram',
        name: ['Kiến trúc hệ thống', 'System architecture'],
        hint: ['Người dùng, dịch vụ và dữ liệu', 'Users, services, and data'],
        build: (d) => {
            const user = d.shape('ellipse', ['Người dùng', 'Users'], 'yellow', 0, 120, 150, 80);
            const app = d.shape('rect', ['Ứng dụng web', 'Web app'], 'blue', 240, 115);
            const api = d.shape('hexagon', ['API', 'API'], 'purple', 500, 110, 170, 100);
            const jobs = d.shape('rect', ['Xử lý nền', 'Background jobs'], 'green', 780, 0);
            const data = d.shape('cylinder', ['Cơ sở dữ liệu', 'Database'], 'orange', 790, 210, 140, 120);
            const other = d.shape('cloud', ['Dịch vụ ngoài', 'External service'], 'gray', 1040, 0, 190, 110);
            d.link(user, app);
            d.link(app, api);
            d.link(api, jobs);
            d.link(api, data);
            d.link(jobs, other);
        },
    },
    {
        id: 'root-cause',
        category: 'diagram',
        name: ['Tìm nguyên nhân gốc', 'Root cause analysis'],
        hint: ['Hỏi "vì sao" năm lần', 'Ask "why" five times'],
        build: (d) => {
            let last = d.shape('rect', ['Vấn đề', 'The problem'], 'red', 0, 0, 200, 90);
            for (let i = 1; i <= 5; i++) {
                const next = d.note(i * 260, i * 60, i === 5 ? 'green' : 'yellow', [`Vì sao? (${i})`, `Why? (${i})`]);
                d.link(last, next);
                last = next;
            }
        },
    },
    {
        id: 'venn',
        category: 'diagram',
        name: ['Biểu đồ Venn', 'Venn diagram'],
        hint: ['Điểm chung và điểm riêng', 'What is shared and what is not'],
        build: (d) => {
            const circle = (x: number, y: number, color: WhiteboardColor) =>
                d.add('shape', { shape: 'ellipse', hollow: true, color, x, y, w: 380, h: 380 });
            circle(0, 0, 'blue');
            circle(240, 0, 'pink');
            circle(120, 210, 'green');
            d.label(['Nhóm A', 'Set A'], 20, 110, 200);
            d.label(['Nhóm B', 'Set B'], 400, 110, 200);
            d.label(['Nhóm C', 'Set C'], 210, 500, 200);
            d.label(['Điểm chung', 'In common'], 210, 270, 200);
        },
    },
    {
        id: 'dot-voting',
        category: 'team',
        name: ['Bỏ phiếu chọn ý tưởng', 'Dot voting'],
        hint: ['Viết phương án rồi mở bỏ phiếu', 'Write the options, then start a vote'],
        build: (d) => {
            d.title(['Chọn phương án nào?', 'Which option do we pick?']);
            for (let i = 0; i < 6; i++) {
                const color = (['yellow', 'blue', 'green', 'pink', 'purple', 'orange'] as const)[i];
                d.note(
                    (i % 3) * 280,
                    Math.floor(i / 3) * 220,
                    color,
                    [`Phương án ${i + 1}`, `Option ${i + 1}`],
                    260,
                    200,
                );
            }
        },
    },
    {
        id: 'lean-coffee',
        category: 'team',
        name: ['Họp không cần chương trình', 'Lean coffee'],
        hint: ['Cả nhóm đề xuất và chọn chủ đề', 'The group proposes and picks the topics'],
        build: (d) =>
            d.columns(
                [
                    [['Muốn bàn', 'To discuss'], 'yellow'],
                    [['Đang bàn', 'Discussing'], 'blue'],
                    [['Đã bàn', 'Discussed'], 'green'],
                    [['Kết luận', 'Takeaways'], 'purple'],
                ],
                { w: 230, h: 520 },
            ),
    },
    {
        id: 'health-check',
        category: 'team',
        name: ['Sức khỏe của nhóm', 'Team health monitor'],
        hint: ['Chấm màu từng mặt, đóng dấu vào ô', 'Rate every area with a stamp'],
        build: (d) =>
            d.table(
                [
                    [
                        ['Khía cạnh', 'Area'],
                        ['Tốt', 'Good'],
                        ['Tạm ổn', 'Fair'],
                        ['Cần cải thiện', 'Needs work'],
                    ],
                    [['Mục tiêu rõ ràng', 'Clear goals'], ...blank(3)],
                    [['Phối hợp', 'Teamwork'], ...blank(3)],
                    [['Tốc độ', 'Speed'], ...blank(3)],
                    [['Chất lượng', 'Quality'], ...blank(3)],
                    [['Niềm vui', 'Fun'], ...blank(3)],
                ],
                0,
                0,
                200,
                70,
            ),
    },
    {
        id: 'team-charter',
        category: 'team',
        name: ['Thỏa thuận của nhóm', 'Team charter'],
        hint: ['Mục đích, vai trò, cách làm việc', 'Purpose, roles, and ways of working'],
        build: (d) => {
            d.section(['Vì sao nhóm này tồn tại?', 'Why does this team exist?'], 'purple', 0, 0, 1350, 150);
            d.columns(
                [
                    [['Vai trò', 'Roles'], 'blue'],
                    [['Cách làm việc', 'Ways of working'], 'green'],
                    [['Khi có bất đồng', 'When we disagree'], 'orange'],
                ],
                { y: 180, h: 420 },
            );
        },
    },
    {
        id: 'team-network',
        category: 'team',
        name: ['Mạng lưới các nhóm', 'Network of teams'],
        hint: ['Nhóm nào phụ thuộc nhóm nào', 'Which teams depend on each other'],
        build: (d) => {
            const ours = d.shape('ellipse', ['Nhóm mình', 'Our team'], 'purple', 330, 200, 190, 110);
            const around: [Text, WhiteboardColor, number, number][] = [
                [['Thiết kế', 'Design'], 'pink', 0, 0],
                [['Hạ tầng', 'Platform'], 'blue', 690, 0],
                [['Kinh doanh', 'Sales'], 'green', 0, 420],
                [['Hỗ trợ', 'Support'], 'orange', 690, 420],
            ];
            const needs: Text = ['cần gì?', 'needs what?'];
            for (const [text, color, x, y] of around) {
                d.link(d.shape('ellipse', text, color, x, y, 160, 90), ours, needs, { arrows: 'both' });
            }
        },
    },
    {
        id: 'icebreaker',
        category: 'team',
        name: ['Làm quen', 'Icebreaker'],
        hint: ['Mỗi người tự giới thiệu', 'Everyone introduces themselves'],
        build: (d) => {
            d.title(['Chào cả nhóm!', 'Hello, team!']);
            for (let i = 0; i < 6; i++) {
                d.add('note', {
                    x: (i % 3) * 320,
                    y: Math.floor(i / 3) * 260,
                    w: 300,
                    h: 240,
                    text: d.say([
                        'Tên của bạn\nMình làm:\nMình thích:\nÍt ai biết là:',
                        'Your name\nI work on:\nI enjoy:\nFew people know that:',
                    ]),
                });
            }
        },
    },
    {
        id: 'annual-calendar',
        category: 'planning',
        name: ['Lịch cả năm', 'Annual calendar'],
        hint: ['Mười hai tháng trên một bảng', 'Twelve months on one board'],
        build: (d) => {
            for (let i = 0; i < 12; i++) {
                const color = (['blue', 'green', 'orange', 'purple'] as const)[Math.floor(i / 3)];
                const month = new Date(Date.UTC(2000, i, 1)).toLocaleString('en', { month: 'long', timeZone: 'UTC' });
                d.section([`Tháng ${i + 1}`, month], color, (i % 4) * 310, Math.floor(i / 4) * 250, 300, 240);
            }
        },
    },
    {
        id: 'sticky-pack',
        category: 'brainstorm',
        name: ['Tập giấy ghi chú', 'Sticky note pack'],
        hint: ['Hai mươi bốn tờ, đủ màu', 'Twenty-four notes in every color'],
        build: (d) => {
            const colors = ['yellow', 'orange', 'pink', 'purple', 'blue', 'green'] as const;
            for (let i = 0; i < 24; i++) d.note((i % 6) * 195, Math.floor(i / 6) * 155, colors[i % 6]);
        },
    },
    {
        id: 'decision-table',
        category: 'planning',
        name: ['So sánh phương án', 'Compare options'],
        hint: ['Chấm từng phương án theo tiêu chí', 'Rate each option against your criteria'],
        build: (d) =>
            d.add('table', {
                head: true,
                ...tableFields(
                    [
                        [
                            ['Tiêu chí', 'Criteria'],
                            ['Phương án A', 'Option A'],
                            ['Phương án B', 'Option B'],
                            ['Phương án C', 'Option C'],
                        ].map(([vi, en]) => d.say([vi, en])),
                        ...emptyCells(5, 4),
                    ],
                    190,
                    56,
                ),
            }),
    },
];

/** The starting content of a template in the reader's language. */
export function templateElements(id: string, locale: string): WhiteboardElement[] {
    const draft = new Draft(locale === 'vi');
    TEMPLATES.find((template) => template.id === id)?.build(draft);
    return draft.elements;
}

export const templateName = (id: string, locale: string) =>
    TEMPLATES.find((template) => template.id === id)?.name[locale === 'vi' ? 0 : 1] ?? '';

const plain = (text: string) => text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replaceAll('đ', 'd');

/** Templates by category and by words in either language. */
export function findTemplates(query: string, category: TemplateCategory | null): BoardTemplate[] {
    const wanted = plain(query.trim());
    return TEMPLATES.filter(
        (template) =>
            (!category || template.category === category) &&
            plain([...template.name, ...template.hint].join('\n')).includes(wanted),
    );
}
