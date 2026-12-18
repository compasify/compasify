export interface CrmStage {
    id: number;
    name: string;
    win_probability: number;
    rotting_days: number | null;
}

export interface CrmDeal {
    id: number;
    pipeline_id?: number;
    stage_id: number;
    stage_name?: string;
    win_probability?: number;
    title: string;
    value_cents: number;
    weighted_value_cents: number;
    currency_code: string;
    status: string;
    customer_account_id?: number | null;
    customer_account_name: string | null;
    delivery_project_id: number | null;
    smart_doc_page_id: number | null;
    days_in_stage: number;
    is_rotting: boolean;
    activity_health: 'closed' | 'scheduled' | 'overdue' | 'missing';
}

export interface CrmLead {
    id: number;
    title: string;
    customer_account_id: number | null;
    contact_id: number | null;
    source: string;
    expected_value_cents: number;
    currency_code: string;
    status: string;
    converted_deal_id: number | null;
    notes: string | null;
}

export interface CrmAccount {
    id: number;
    name: string;
    domain?: string | null;
    tier?: string;
    arr_cents?: number;
    currency_code?: string;
}

export interface CrmContact {
    id: number;
    customer_account_id: number | null;
    first_name: string;
    last_name: string | null;
    email: string | null;
    phone: string | null;
    job_title: string | null;
}

export interface CrmProduct {
    id: number;
    sku: string | null;
    name: string;
    description: string | null;
    unit_price_cents: number;
    currency_code: string;
    billing_cycle: string;
    blueprint_id: number | null;
}

export interface CrmActivity {
    id: number;
    deal_id: number | null;
    lead_id: number | null;
    customer_account_id: number | null;
    kind: string;
    subject: string;
    due_at: string;
    completed_at: string | null;
    notes: string | null;
}

export interface CrmLineItem {
    id: number;
    deal_id: number;
    product_id: number | null;
    description: string;
    quantity: number;
    unit_price_cents: number;
    discount_pct: number;
    total_cents: number;
}

export interface CrmBlueprintOption {
    id: number;
    name: string;
    template: string;
}

export interface CrmPayload {
    is_enabled: boolean;
    is_admin?: boolean;
    default_currency: string;
    stages: CrmStage[];
    deals: CrmDeal[];
    leads: CrmLead[];
    products: CrmProduct[];
    accounts: CrmAccount[];
    contacts: CrmContact[];
    activities: CrmActivity[];
    line_items: CrmLineItem[];
    blueprints: CrmBlueprintOption[];
    summary: {
        open_value_cents: number;
        weighted_forecast_cents: number;
        won_value_cents: number;
        rotting_deals_count: number;
        missing_activity_count: number;
    };
}

export type CrmMutationFn = (
    url: string,
    method: 'POST' | 'PATCH' | 'PUT' | 'DELETE',
    body: unknown,
    successMessage: string,
    onSuccess?: () => void,
) => Promise<boolean>;

export const fmtMoney = (cents: number, currency: string) =>
    `${currency} ${(cents / 100).toLocaleString(undefined, { minimumFractionDigits: 0 })}`;
