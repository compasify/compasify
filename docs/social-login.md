# Social Login & Microsoft Entra ID Setup Guide

> Vietnamese version: [social-login.vi.md](social-login.vi.md)

Compasify supports simultaneous sign-in with **Google**, **Microsoft** (both personal Microsoft accounts and organizational Microsoft Entra ID / Microsoft 365 work & school accounts), and **GitHub** (including GitHub Enterprise Server).

A single user can sign in interchangeably with any of the three providers and manage linked accounts from **Profile Settings (`/profile`)**.

---

## 1. Before You Start

### System-Wide Settings vs. Per-Organization OIDC SSO

| Mode | Where to configure | Who can manage | Scope | Best for |
| --- | --- | --- | --- | --- |
| **System-Wide Social Login** | **Admin → System Settings** (`/admin/system-settings`) or `.env` | **Super-Admin** | Entire Compasify instance (all users & orgs) | Enabling **Google**, **Microsoft (personal + org)**, and **GitHub** buttons on `/login` and `/register`. Takes effect immediately without restarting the server. |
| **Per-Organization OIDC SSO** | **Admin → Integrations → OIDC SSO** (`/admin/integrations`) | **Organization Admin** | One specific organization | Enterprise SSO for a single org (Entra ID, Keycloak, Okta, Authentik) with automatic org membership and external group-to-group mapping. |

### Configuration Precedence & Visibility

For each provider (`google`, `microsoft`, `github`), Compasify resolves settings independently:

1. **Admin → System Settings** (stored in PostgreSQL, `client_secret` encrypted with AES-256-GCM using `APP_KEY`) — **highest priority**, applies immediately without restart.
2. **Environment variables (`.env`)** — used automatically when a field is left empty in System Settings.
3. **Unconfigured or disabled providers** — if a provider has no Client ID + Client Secret in either System Settings or `.env` (or is toggled off in System Settings), it is automatically `Disabled`, hidden from `/login` and `/register`, and `/auth/{provider}/redirect` returns `404`.

### Prerequisites

1. Make sure database migrations are up to date (so `social_auth_providers` and `user_social_accounts` exist):
   ```bash
   laravel migrate
   ```
   *(Or `cargo run -- migrate` if the `laravel` CLI is not installed.)*
2. Verify `APP_URL` in `.env` matches the public URL users open in their browser (for example `http://localhost:8000` locally or `https://compasify.yourcompany.com` in production, with no trailing slash).
3. Sign in with a **Super-Admin** account to access `/admin/system-settings`.

### Callback URLs Quick Reference

Register these exact callback URLs in each provider's developer console:

| Provider | Local development (`APP_URL=http://localhost:8000`) | Production (`APP_URL=https://compasify.com`) |
| --- | --- | --- |
| **Google** | `http://localhost:8000/auth/google/callback` | `https://compasify.com/auth/google/callback` |
| **Microsoft** | `http://localhost:8000/auth/microsoft/callback` | `https://compasify.com/auth/microsoft/callback` |
| **GitHub** | `http://localhost:8000/auth/github/callback` | `https://compasify.com/auth/github/callback` |
| **Org OIDC SSO** *(optional)* | `http://localhost:8000/auth/oidc/<slug>/callback` | `https://compasify.com/auth/oidc/<slug>/callback` |

> You can also click the **Copy** icon next to **Callback URL** inside **Admin → System Settings** to avoid typos.

---

## 2. Google Setup (Personal Gmail & Google Workspace)

### Step 1: Create or select a Google Cloud project

1. Open [Google Cloud Console](https://console.cloud.google.com/).
2. Click the project selector in the top bar and either select an existing project or click **New Project** (e.g., `Compasify Auth`).

### Step 2: Configure the OAuth Consent Screen

1. In the left navigation, open **APIs & Services → OAuth consent screen** (or **Google Auth Platform → Overview → Get started**).
2. Fill in **App Information**:
   - **App name**: `Compasify`
   - **User support email**: your admin email
3. Choose **Audience / User Type**:
   - **External**: allows both personal `@gmail.com` accounts and any Google Workspace organization account.
   - **Internal** *(Google Workspace customers only)*: restricts sign-in strictly to users in your Google Workspace organization.
4. Enter **Developer contact email** and save.
5. Under **Data Access / Scopes**, ensure standard OIDC scopes are included (Google grants these by default):
   - `openid`
   - `.../auth/userinfo.email`
   - `.../auth/userinfo.profile`
6. *(If External)* Under **Audience / Publishing status**:
   - While in **Testing** mode, only emails added under **Test users** can sign in.
   - Click **Publish App** when ready for general users (basic `openid`, `email`, `profile` scopes do not require sensitive-scope verification).

### Step 3: Create the OAuth 2.0 Web Client

1. Open **APIs & Services → Credentials → + Create Credentials → OAuth client ID** (or **Google Auth Platform → Clients → Create client**).
2. Set **Application type** to **Web application**.
3. Set **Name** to `Compasify Web`.
4. Under **Authorized JavaScript origins** *(optional)*, add:
   - `http://localhost:8000` (local)
   - `https://compasify.com` (production)
5. Under **Authorized redirect URIs**, click **+ Add URI** and add:
   - `http://localhost:8000/auth/google/callback`
   - `https://compasify.com/auth/google/callback`
6. Click **Create**.
7. Copy both values from the confirmation modal:
   - **Client ID** (ends with `.apps.googleusercontent.com`)
   - **Client secret** (starts with `GOCSPX-...`)

### Step 4: Configure Google in Compasify

**Option A — Admin UI (Recommended, no restart required):**
1. Open **Admin → System Settings** (`/admin/system-settings`).
2. Scroll to **Social login providers (System-wide)** → **Google**.
3. Toggle **Enabled** ON.
4. Paste **Client ID** and **Client Secret**.
5. *(Optional)* To restrict logins to specific Google Workspace domains, enter one domain per line in **Allowed Google Workspace domains** (e.g. `yourcompany.com`). Leave empty to allow personal Gmail and any Workspace domain.
6. Click **Save**. The badge immediately changes to **Live OAuth** (`Source: System Settings`).

**Option B — `.env` fallback:**
```ini
OAUTH_MODE=auto
GOOGLE_CLIENT_ID=your-id.apps.googleusercontent.com
GOOGLE_CLIENT_SECRET=GOCSPX-your-secret
GOOGLE_REDIRECT_URI=
GOOGLE_ALLOWED_DOMAINS=
```

### Google Troubleshooting

| Error | Cause | Fix |
| --- | --- | --- |
| `Error 400: redirect_uri_mismatch` | Callback URL sent by Compasify does not match Google Console exactly (scheme, host, port, or path). | Copy the exact **Callback URL** from `/admin/system-settings` into **Authorized redirect URIs** and wait 1–2 minutes for Google propagation. |
| `Error 403: access_denied` (App has not completed Google verification) | Consent screen is still in **Testing** mode and the user is not listed as a Test user. | Add the user under **Test users**, or click **Publish App**. |
| `Your Google Workspace domain is not permitted` | `Allowed Google Workspace domains` is set and the user signed in with personal Gmail or another domain. | Clear **Allowed Google Workspace domains** or add the user's Workspace domain. |

---

## 3. Microsoft Setup (Personal + Organizational Entra ID / Microsoft 365)

Microsoft sign-in in Compasify supports **personal Microsoft accounts** (`@outlook.com`, `@hotmail.com`, `@live.com`) AND **organizational work/school accounts** (Microsoft Entra ID / Azure AD / Microsoft 365) simultaneously.

### Step 1: Choose Your Account Scope First

Decide who should be allowed to sign in with Microsoft, because your choice in Microsoft Entra **must match** Compasify's **Supported Microsoft accounts** setting:

| Who can sign in | Azure **Supported account types** option | Compasify **Supported Microsoft accounts** (`MICROSOFT_TENANT`) |
| --- | --- | --- |
| **Both personal & any company/school Microsoft account** *(most common)* | Accounts in any organizational directory (Any Microsoft Entra ID tenant - Multitenant) and personal Microsoft accounts | `Personal + Organization accounts (common)` (`common`) |
| **Any company/school Microsoft account only** (no personal Outlook/Hotmail) | Accounts in any organizational directory (Any Microsoft Entra ID tenant - Multitenant) | `Work & school organizations only (organizations)` (`organizations`) |
| **Only your own company's Entra ID tenant** | Accounts in this organizational directory only (Single tenant) | `Single Entra ID tenant` → paste your **Directory (tenant) ID** |
| **Personal Microsoft accounts only** | Personal Microsoft accounts only | `Personal Microsoft accounts only (consumers)` (`consumers`) |

### Step 2: Register an Application in Microsoft Entra ID

1. Open the [Microsoft Entra admin center](https://entra.microsoft.com/) (or [Azure Portal](https://portal.azure.com/) → **Microsoft Entra ID**).
2. Go to **Identity → Applications → App registrations → + New registration**.
3. Fill out the form:
   - **Name**: `Compasify`
   - **Supported account types**: select the option matching the table in Step 1 (for both personal & org accounts, choose **Accounts in any organizational directory ... and personal Microsoft accounts**).
   - **Redirect URI**:
     - Select platform: **Web**
     - Enter URI: `http://localhost:8000/auth/microsoft/callback`
4. Click **Register**.
5. On the **Overview** page, copy:
   - **Application (client) ID** (UUID)
   - **Directory (tenant) ID** (UUID — needed if you use Single-tenant mode or want to add your org to Allowed/Trusted Tenants)
6. *(If you also have a production URL)* Go to **Manage → Authentication → Web → Add URI** and add `https://compasify.com/auth/microsoft/callback`, then click **Save**.

### Step 3: Create a Client Secret

1. Go to **Manage → Certificates & secrets → Client secrets → + New client secret**.
2. Enter a description (e.g. `Compasify Prod`) and choose an expiration period (e.g. `12 months` or `24 months`).
3. Click **Add**.
4. **IMPORTANT**: Immediately copy the **Value** column (NOT the **Secret ID** column!). Microsoft hides the Value once you leave the page.

### Step 4: Configure Optional Claim `xms_edov` (CRITICAL for Organizational Accounts)

By default, Microsoft Entra ID does **not** include the standard OIDC `email_verified` claim in organizational ID tokens. To prevent cross-tenant email spoofing, Microsoft provides the **`xms_edov`** (*Email Domain Owner Verified*) optional claim.

1. In your App Registration, go to **Manage → Token configuration**.
2. Click **+ Add optional claim**.
3. Select Token type: **ID**.
4. Check **`xms_edov`** (and optionally **`email`** and **`upn`** if available).
5. Click **Add**. If Azure prompts *"Turn on the Microsoft Graph email permission"*, check the box and click **Add**.
6. Go to **Manage → API permissions** and confirm these **Microsoft Graph (Delegated)** permissions are present:
   - `openid`
   - `email`
   - `profile`
   - *(If your company disables user self-consent, an Entra ID Global/Application Administrator should click **Grant admin consent for \<Org\>**.)*

#### How Compasify Verifies Microsoft Organizational Emails

Compasify marks a Microsoft account's email as verified if **any** of the following holds:
1. It is a **personal Microsoft account** (consumer tenant `9188040d-6c67-4c5b-b112-36a304b66dad`).
2. The ID token contains **`xms_edov`** = `true`, `1`, or `"1"`.
3. Compasify is configured in **Single Entra ID tenant** mode matching the user's `tid`.
4. The user's `tid` is listed in **Trusted Entra ID Tenant IDs** (`MICROSOFT_TRUSTED_TENANTS`).

> **Note on `email` vs `preferred_username`:** Many Microsoft Entra ID accounts without an Exchange mailbox omit the `email` claim and only return `preferred_username` / `upn`. Compasify automatically falls back to `preferred_username` and `upn` (ignoring synthetic `#EXT#` B2B guest UPNs).

### Step 5: Configure Microsoft in Compasify

**Option A — Admin UI (Recommended, no restart required):**
1. Open **Admin → System Settings** (`/admin/system-settings`).
2. Scroll to **Social login providers (System-wide)** → **Microsoft (Personal & Entra ID)**.
3. Toggle **Enabled** ON.
4. Paste **Application (client) ID** into **Client ID** and the secret **Value** into **Client Secret**.
5. Choose **Supported Microsoft accounts** matching Step 1:
   - `common` for Personal + Organization accounts
   - `organizations` for Work/School organizations only
   - `consumers` for Personal only
   - `Single Entra ID tenant` + enter your **Directory (tenant) ID**
6. *(Optional)* **Allowed Entra ID Tenant IDs**: restrict organizational logins strictly to specific Tenant GUIDs (one per line).
7. *(Optional)* **Trusted Entra ID Tenant IDs**: list Tenant GUIDs whose emails you explicitly trust even if `xms_edov` is not configured.
8. Click **Save**.

**Option B — `.env` fallback:**
```ini
OAUTH_MODE=auto
MICROSOFT_CLIENT_ID=your-application-client-id
MICROSOFT_CLIENT_SECRET=your-secret-value
MICROSOFT_TENANT=common
MICROSOFT_REDIRECT_URI=
MICROSOFT_ALLOWED_TENANTS=
MICROSOFT_TRUSTED_TENANTS=
```

### Optional: Per-Organization Microsoft Entra ID OIDC SSO (with Group Sync)

If an individual organization in Compasify wants its own dedicated Entra ID SSO button with automatic group-to-role mapping:

1. Open **Admin → Integrations → OIDC SSO** (`/admin/integrations`) inside that organization.
2. Click **Add OIDC provider** and choose Preset: **Microsoft Entra ID**.
3. Set:
   - **Name**: e.g. `Contoso Entra ID`
   - **Slug**: e.g. `contoso-entra`
   - **Issuer URL**:
     - Single-tenant: `https://login.microsoftonline.com/<tenant-id>/v2.0`
     - Multi-tenant orgs: `https://login.microsoftonline.com/organizations/v2.0`
   - **Discovery URL**:
     - Single-tenant: `https://login.microsoftonline.com/<tenant-id>/v2.0/.well-known/openid-configuration`
     - Multi-tenant orgs: `https://login.microsoftonline.com/organizations/v2.0/.well-known/openid-configuration`
   - **Client ID** & **Client Secret** from your Entra App Registration.
4. In Entra ID **Authentication → Web → Redirect URIs**, add the OIDC callback URL:
   - `https://compasify.com/auth/oidc/contoso-entra/callback`
5. *(Optional for group sync)* In Entra ID **Token configuration → + Add groups claim**, include Security groups in the ID token, then map Entra Group Object IDs to Compasify group slugs in **Group mapping** JSON:
   ```json
   {
     "00000000-1111-2222-3333-444444444444": "engineering"
   }
   ```
6. Click **Save**, then click **Test Discovery** to confirm Discovery + JWKS verification passes.

### Microsoft Troubleshooting

| Error | Cause | Fix |
| --- | --- | --- |
| `AADSTS50011: The redirect URI specified in the request does not match` | Callback URL is missing or different in Entra ID → **Authentication → Web**. | Add the exact **Callback URL** shown in `/admin/system-settings`. |
| `AADSTS50194: Application is not configured as a multi-tenant application` | App Registration is **Single tenant**, while Compasify is set to `common` or `organizations`. | Either switch Compasify to **Single Entra ID tenant** with your Tenant ID, OR change **Supported account types** in Entra ID. |
| `AADSTS7000215: Invalid client secret provided` | You pasted the **Secret ID** instead of the secret **Value**. | Create a new client secret in Entra ID and paste its **Value** column. |
| `AADSTS65001` / "Need admin approval" | Organization requires Entra ID admin consent for third-party apps. | Have an Entra ID admin click **Grant admin consent** or approve the enterprise app. |
| `Your Microsoft organization account email could not be verified` | Multi-tenant org login arrived without `xms_edov` and the tenant is not trusted. | Enable `xms_edov` in Entra ID **Token configuration** (Step 4), OR add the Tenant ID to **Trusted Entra ID Tenant IDs**, OR switch to Single-tenant mode. |

---

## 4. GitHub Setup (GitHub.com & GitHub Enterprise Server)

> **Important GitHub limitation:** A GitHub OAuth App only accepts **one** Authorization callback URL. Create **separate OAuth Apps** for local development (`http://localhost:8000/auth/github/callback`) and production (`https://compasify.com/auth/github/callback`).

### Step 1: Create a GitHub OAuth App

1. Sign in to GitHub and open **Settings → Developer settings → OAuth Apps** (`https://github.com/settings/developers`).
   - *(Recommended for teams)* You can also create it under your GitHub Organization: **Organization Settings → Developer settings → OAuth Apps**.
2. Click **New OAuth App**.
3. Fill in the fields:
   - **Application name**: `Compasify` (or `Compasify Local`)
   - **Homepage URL**: `http://localhost:8000` (or `https://compasify.com`)
   - **Authorization callback URL**: `http://localhost:8000/auth/github/callback` (or `https://compasify.com/auth/github/callback`)
4. Click **Register application**.
5. On the app page:
   - Copy **Client ID**.
   - Click **Generate a new client secret**, confirm your GitHub password/2FA, and immediately copy the **Client Secret**.

### Step 2: Configure GitHub in Compasify

**Option A — Admin UI (Recommended, no restart required):**
1. Open **Admin → System Settings** (`/admin/system-settings`).
2. Scroll to **Social login providers (System-wide)** → **GitHub**.
3. Toggle **Enabled** ON.
4. Paste **Client ID** and **Client Secret**.
5. Leave **GitHub Base URL** as `https://github.com` (or enter your **GitHub Enterprise Server** URL such as `https://github.yourcompany.com` — Compasify automatically calls `/api/v3` on Enterprise Server).
6. Click **Save**.

**Option B — `.env` fallback:**
```ini
OAUTH_MODE=auto
GITHUB_CLIENT_ID=your-github-client-id
GITHUB_CLIENT_SECRET=your-github-client-secret
GITHUB_REDIRECT_URI=
GITHUB_URL=https://github.com
```

### GitHub Troubleshooting

| Error | Cause | Fix |
| --- | --- | --- |
| `The redirect_uri MUST match the registered callback URL` | GitHub OAuth App callback URL does not match your current domain/port. | Update **Authorization callback URL** in GitHub OAuth App (use separate apps for local vs. prod). |
| `We couldn't confirm your email address or account` | The user's GitHub primary email is unverified. | Verify the primary email in GitHub **Settings → Emails**. (Private/hidden GitHub emails still work because Compasify requests the `user:email` scope.) |

---

## 5. Simultaneous Login, Account Linking & Security

### Automatic Linking (Same Verified Email)
- If a user signs in with **Google** (`alex@company.com`) and later signs in with **Microsoft** or **GitHub** using the same verified email (`alex@company.com`), Compasify automatically links all providers to the **same user account** in `user_social_accounts`.
- **Break-glass Super-Admin protection:** Local password super-admin accounts (`auth_source = 'local'` and `is_super_admin = true`) are **never** auto-linked by email during unauthenticated sign-in. Instead, sign in with your password first and connect Google/Microsoft/GitHub explicitly from **Profile Settings**.

### Manual Linking & Unlinking (Different Emails)
1. Open **Profile Settings** (`/profile`) → **Connected login providers**.
2. Click **Connect** next to Google, Microsoft, or GitHub to link an account even if it uses a different email address (for example, linking a personal GitHub email to your corporate Compasify account).
3. Click **Disconnect** to remove a provider. To prevent account lockout, Compasify requires either a password or at least one other connected provider before disconnecting the last social login.

### Two-Factor Authentication (2FA) & Workspaces
- If a user has **2FA (TOTP)** enabled, signing in via Google, Microsoft, or GitHub still redirects to `/two-factor-challenge`.
- All social logins are recorded under **Profile Settings → Active sessions**.
- Signing up via Google, Microsoft, or GitHub does **not** automatically create an organization unless self-service organization creation is enabled in System Settings.

---

## 6. Post-Setup Verification Checklist

1. Open **Admin → System Settings** (`/admin/system-settings`) and verify each configured provider shows badge **`Live OAuth`** (and **`Source: System Settings`** or **`Source: .env`**).
2. Open `/login` in an incognito/private browser window:
   - Confirm only the configured & enabled providers (Google, Microsoft, GitHub) appear on `/login`.
   - Click **Continue with Google** → verify redirect goes to `accounts.google.com`.
   - Click **Continue with Microsoft** → verify redirect goes to `login.microsoftonline.com/<tenant>/oauth2/v2.0/authorize` and test both a personal and an organizational Microsoft account (if using `common`).
   - Click **Continue with GitHub** → verify redirect goes to `github.com/login/oauth/authorize`.
3. After signing in, open **Profile Settings (`/profile`)** and confirm the provider appears under **Connected login providers** (with `Organization (Entra ID)` or `Personal account` badge for Microsoft).

---

## 7. Complete `.env` Reference

```ini
# auto (default): Live when credentials exist; Disabled when unconfigured
# live:           Live only (unconfigured providers return 404)
# disabled:       Disable all social login providers
OAUTH_MODE=auto

# Google
GOOGLE_CLIENT_ID=
GOOGLE_CLIENT_SECRET=
GOOGLE_REDIRECT_URI=
GOOGLE_ALLOWED_DOMAINS=

# Microsoft (Personal + Entra ID Organization)
MICROSOFT_CLIENT_ID=
MICROSOFT_CLIENT_SECRET=
MICROSOFT_TENANT=common
MICROSOFT_REDIRECT_URI=
MICROSOFT_ALLOWED_TENANTS=
MICROSOFT_TRUSTED_TENANTS=

# GitHub (and GitHub Enterprise Server)
GITHUB_CLIENT_ID=
GITHUB_CLIENT_SECRET=
GITHUB_REDIRECT_URI=
GITHUB_URL=https://github.com
```
