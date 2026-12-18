import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
    type AiProviderConfigSummary,
    AiProviderSettingsCard,
    extractApiError,
    shouldOfferEnableLocalHint,
} from '../AiProviderSettingsCard';

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

const baseConfig: AiProviderConfigSummary = {
    scope: 'organization',
    organization_id: 1,
    enabled: false,
    provider: 'openai_compatible',
    base_url: 'https://ai.example.com/v1',
    chat_model: 'qwen',
    embedding_model: null,
    has_api_key: true,
    allow_local_endpoint: false,
    ssrf_allowlist: [],
    updated_at: '2026-12-17T10:00:00Z',
};

describe('AiProviderSettingsCard', () => {
    it('renders fetch-models action and model inputs when manageable', () => {
        const html = renderToStaticMarkup(
            <AiProviderSettingsCard
                id="ai-settings"
                scope="organization"
                initialConfig={baseConfig}
                endpointBase="/organizations/settings/ai"
                canManage
            />,
        );

        expect(html).toContain('id="ai-settings"');
        expect(html).toContain('data-testid="ai-fetch-models-btn-organization"');
        expect(html).toContain('data-testid="ai-chat-model-input-organization"');
        expect(html).toContain('data-testid="ai-embedding-model-input-organization"');
        expect(html).not.toContain('data-testid="ai-ssrf-allowlist-input-organization"');
    });

    it('hides fetch-models action when read-only and shows allowlist when local endpoints are enabled', () => {
        const html = renderToStaticMarkup(
            <AiProviderSettingsCard
                scope="system"
                initialConfig={{
                    ...baseConfig,
                    scope: 'system',
                    allow_local_endpoint: true,
                    ssrf_allowlist: ['ai.example.com'],
                }}
                endpointBase="/admin/settings/ai"
                canManage={false}
            />,
        );

        expect(html).not.toContain('data-testid="ai-fetch-models-btn-system"');
        expect(html).toContain('data-testid="ai-ssrf-allowlist-input-system"');
        expect(html).toContain('ai.example.com');
    });

    it('offers the enable-LAN hint only for non-metadata SSRF failures when local endpoints are off', () => {
        const lanError =
            "Connection failed: Endpoint failed SSRF validation: SSRF policy blocked target 'ai.example.com': target resolved to blocked IP '192.168.1.20'";
        expect(
            shouldOfferEnableLocalHint({
                canManage: true,
                isLocalCapable: true,
                allowLocalEndpoint: false,
                message: lanError,
            }),
        ).toBe(true);

        expect(
            shouldOfferEnableLocalHint({
                canManage: true,
                isLocalCapable: true,
                allowLocalEndpoint: true,
                message: lanError,
            }),
        ).toBe(false);

        expect(
            shouldOfferEnableLocalHint({
                canManage: true,
                isLocalCapable: false,
                allowLocalEndpoint: false,
                message: lanError,
            }),
        ).toBe(false);

        expect(
            shouldOfferEnableLocalHint({
                canManage: false,
                isLocalCapable: true,
                allowLocalEndpoint: false,
                message: lanError,
            }),
        ).toBe(false);

        expect(
            shouldOfferEnableLocalHint({
                canManage: true,
                isLocalCapable: true,
                allowLocalEndpoint: false,
                message:
                    "Endpoint failed SSRF validation: SSRF policy blocked target '169.254.169.254': cloud metadata IP addresses are unconditionally blocked",
            }),
        ).toBe(false);
    });

    it('extracts the first validation error before falling back to message or default text', () => {
        expect(
            extractApiError(
                {
                    message: 'Validation failed',
                    errors: { api_key: ['Re-enter the API key first.'] },
                },
                'fallback',
            ),
        ).toBe('Re-enter the API key first.');
        expect(extractApiError({ message: 'Upstream 502' }, 'fallback')).toBe('Upstream 502');
        expect(extractApiError(null, 'fallback')).toBe('fallback');
    });
});
