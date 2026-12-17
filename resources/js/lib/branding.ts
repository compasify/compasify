import type { SystemBrandingProps } from '@/types/auth';

declare global {
    interface Window {
        __COMPASIFY_APP_NAME__?: string;
    }
}

const HEX_RE = /^#[0-9a-fA-F]{6}$/;

function hexToRgb(hex: string): [number, number, number] {
    const clean = hex.slice(1);
    return [
        Number.parseInt(clean.slice(0, 2), 16),
        Number.parseInt(clean.slice(2, 4), 16),
        Number.parseInt(clean.slice(4, 6), 16),
    ];
}

function rgbToHex(r: number, g: number, b: number): string {
    const clamp = (n: number) => Math.max(0, Math.min(255, Math.round(n)));
    return '#' + [clamp(r), clamp(g), clamp(b)].map((v) => v.toString(16).padStart(2, '0')).join('');
}

function mixHex(baseHex: string, targetHex: string, weight: number): string {
    const [r1, g1, b1] = hexToRgb(baseHex);
    const [r2, g2, b2] = hexToRgb(targetHex);
    return rgbToHex(r1 + (r2 - r1) * weight, g1 + (g2 - g1) * weight, b1 + (b2 - b1) * weight);
}

const ACCENT_STYLE_ID = 'compasify-dynamic-brand-accent';

export function applyBrandAccentColor(hex: string | null | undefined): void {
    if (typeof document === 'undefined') return;
    const existing = document.getElementById(ACCENT_STYLE_ID);

    const cleaned = hex?.trim();
    if (!cleaned || !HEX_RE.test(cleaned)) {
        existing?.remove();
        updateThemeColorMeta('#0C66E4');
        return;
    }

    const lightPrimary = cleaned;
    const lightHover = mixHex(cleaned, '#000000', 0.16);
    const lightSubtle = mixHex(cleaned, '#ffffff', 0.88);
    const lightFocus = mixHex(cleaned, '#ffffff', 0.2);

    const darkPrimary = mixHex(cleaned, '#ffffff', 0.28);
    const darkHover = mixHex(cleaned, '#ffffff', 0.45);
    const darkSubtle = mixHex(cleaned, '#1d2125', 0.82);

    const css = `:root {
  --accent-primary: ${lightPrimary};
  --accent-primary-hover: ${lightHover};
  --accent-subtle: ${lightSubtle};
  --accent-fg: ${lightPrimary};
  --focus-ring: ${lightFocus};
  --status-in-progress-bg: ${lightSubtle};
  --status-in-progress-fg: ${lightPrimary};
}
.dark {
  --accent-primary: ${darkPrimary};
  --accent-primary-hover: ${darkHover};
  --accent-subtle: ${darkSubtle};
  --accent-fg: ${darkPrimary};
  --focus-ring: ${darkPrimary};
  --status-in-progress-bg: ${darkSubtle};
  --status-in-progress-fg: ${darkPrimary};
}`;

    let styleEl = existing as HTMLStyleElement | null;
    if (!styleEl) {
        styleEl = document.createElement('style');
        styleEl.id = ACCENT_STYLE_ID;
        document.head.appendChild(styleEl);
    }
    styleEl.textContent = css;
    updateThemeColorMeta(lightPrimary);
}

function updateThemeColorMeta(color: string): void {
    if (typeof document === 'undefined') return;
    const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
    if (meta) {
        meta.content = color;
    }
}

export function applyFavicon(faviconUrl: string | null | undefined): void {
    if (typeof document === 'undefined') return;
    const dynamicId = 'compasify-dynamic-favicon';
    const existing = document.getElementById(dynamicId) as HTMLLinkElement | null;

    if (!faviconUrl) {
        existing?.remove();
        return;
    }

    // Remove static fallback icon links when switching to custom favicon dynamically
    document
        .querySelectorAll<HTMLLinkElement>('link[rel="icon"]:not(#compasify-dynamic-favicon)')
        .forEach((el) => el.remove());

    let link = existing;
    if (!link) {
        link = document.createElement('link');
        link.id = dynamicId;
        link.rel = 'icon';
        document.head.appendChild(link);
    }
    if (link.getAttribute('href') !== faviconUrl) {
        link.href = faviconUrl;
    }
}

export function applySystemBranding(branding: SystemBrandingProps | undefined, fallbackAppName?: string): void {
    if (typeof window === 'undefined') return;
    const resolvedName = branding?.appName?.trim() || fallbackAppName?.trim() || 'Compasify';
    window.__COMPASIFY_APP_NAME__ = resolvedName;
    applyBrandAccentColor(branding?.brandAccentColor);
    if (branding) {
        applyFavicon(branding.faviconUrl);
    }
}

export function resolveSupportHref(branding?: SystemBrandingProps | null): string | null {
    if (!branding) return null;
    if (branding.supportUrl && branding.supportUrl.trim()) {
        return branding.supportUrl.trim();
    }
    if (branding.supportEmail && branding.supportEmail.trim()) {
        return `mailto:${branding.supportEmail.trim()}`;
    }
    return null;
}
