/** What a design is made of; the engine in `crates/compasify-design` owns the format. */

export type DesignUnit = 'px' | 'mm' | 'cm' | 'in';

export interface GradientFill {
    gradient: 'linear' | 'radial';
    angle?: number;
    stops: { color: string; at: number }[];
}
export type Fill = string | GradientFill | { image: string; opacity?: number };

export interface Stroke {
    color: string;
    width: number;
    dash?: 'solid' | 'dashed' | 'dotted';
}

export interface Run {
    text: string;
    font?: string;
    size?: number;
    weight?: number;
    italic?: boolean;
    underline?: boolean;
    strike?: boolean;
    color?: string;
}

export interface TextEffect {
    type: 'shadow' | 'lift' | 'hollow' | 'splice' | 'outline' | 'echo' | 'glitch' | 'neon' | 'background';
    color?: string;
    amount?: number;
    direction?: number;
}

export interface PhotoFilter {
    brightness?: number;
    contrast?: number;
    saturation?: number;
    warmth?: number;
    tint?: number;
    fade?: number;
    blur?: number;
    vignette?: number;
    sepia?: number;
    duotone?: [string, string];
}

export interface TableCell {
    text: string;
    fill?: string;
    color?: string;
    weight?: number;
    align?: TextAlign;
}

export type TextAlign = 'left' | 'center' | 'right' | 'justify';
export type ChartKind =
    | 'column'
    | 'bar'
    | 'stacked_column'
    | 'stacked_bar'
    | 'line'
    | 'area'
    | 'pie'
    | 'donut'
    | 'radar'
    | 'progress_bar'
    | 'progress_ring';
export type LineCap = 'none' | 'arrow' | 'triangle' | 'circle' | 'square' | 'diamond' | 'bar';

export interface DesignElement {
    id: string;
    type: 'text' | 'shape' | 'line' | 'path' | 'image' | 'svg' | 'table' | 'chart' | 'qr';
    x: number;
    y: number;
    w: number;
    h: number;
    rotation?: number;
    flip_x?: boolean;
    flip_y?: boolean;
    locked?: boolean;
    hidden?: boolean;
    name?: string;
    group?: string;
    link?: string;
    opacity?: number;
    blend?: string;
    shadow?: { x?: number; y?: number; blur?: number; color: string };
    fill?: Fill;
    stroke?: Stroke;
    radius?: number;
    text?: string;
    runs?: Run[];
    font?: string;
    size?: number;
    weight?: number;
    italic?: boolean;
    underline?: boolean;
    strike?: boolean;
    uppercase?: boolean;
    color?: string;
    align?: TextAlign;
    valign?: 'top' | 'middle' | 'bottom';
    line_height?: number;
    letter_spacing?: number;
    list?: 'bullet' | 'number' | 'check';
    padding?: number;
    effect?: TextEffect;
    curve?: number;
    shape?: string;
    from?: [number, number];
    to?: [number, number];
    route?: 'straight' | 'elbow' | 'curve';
    start?: LineCap;
    end?: LineCap;
    d?: string;
    view?: [number, number];
    src?: string;
    ratio?: number;
    crop?: { x: number; y: number; zoom: number };
    fit?: 'cover' | 'contain';
    filter?: PhotoFilter;
    svg?: string;
    colors?: Record<string, string>;
    rows?: TableCell[][];
    columns?: number[];
    header?: boolean;
    header_fill?: string;
    header_color?: string;
    stripe?: string;
    chart?: ChartKind;
    labels?: string[];
    series?: { name?: string; values: number[]; color?: string }[];
    palette?: string[];
    legend?: boolean;
    values?: boolean;
    value?: string;
}

/** An element before the engine has given it an id and a size. */
export type NewElement = Partial<DesignElement> & Pick<DesignElement, 'type'>;

export interface DesignPage {
    id: string;
    name?: string;
    width?: number;
    height?: number;
    background?: Fill;
    elements: DesignElement[];
    notes?: string;
}

export interface DesignDocument {
    width: number;
    height: number;
    unit: DesignUnit;
    bleed?: number;
    palette?: string[];
    pages: DesignPage[];
}

export type DesignOp = { op: string } & Record<string, unknown>;

export interface DesignProblem {
    page: number;
    ids: string[];
    kind: string;
    problem: string;
}

export interface DesignFont {
    family: string;
    category: string;
    files: { id?: number; weight: number; italic: boolean; url: string }[];
}

export interface DesignBrand {
    kit: {
        colors: { name: string; color: string }[];
        heading_font: string | null;
        body_font: string | null;
        guidance: string;
    };
    logos: { id: number; name: string; url: string }[];
    fonts: DesignFont[];
    can_edit: boolean;
}

export interface DesignPhoto {
    title: string;
    creator: string;
    url: string;
    thumbnail: string;
    width: number;
    height: number;
    source: string;
}

export interface DesignIcon {
    icon: string;
    style: 'line' | 'solid' | 'duotone';
    svg: string;
}

export interface DesignVersion {
    id: number;
    version: number;
    name: string | null;
    author: string | null;
    created_at: string;
}

export type DesignKind = 'design' | 'interface';

/** A design as lists show it. */
export interface DesignSummary {
    id: number;
    title: string;
    url: string;
    /** `design` is made for print and posts, `interface` for screens. It never changes. */
    kind: DesignKind;
    /** The version of the library an interface design publishes; null when it publishes none. */
    library_revision: string | null;
    /** Null until an interface design is first saved. */
    thumbnail_url: string | null;
    version: number;
    width: number;
    height: number;
    unit: DesignUnit;
    page_count: number;
    project: { id: number; key: string; name: string; avatar_color: string | null; avatar_url: string | null } | null;
    owner: { id: number; name: string; avatar_url: string | null } | null;
    is_favorite: boolean;
    archived_at: string | null;
    updated_at: string;
}
