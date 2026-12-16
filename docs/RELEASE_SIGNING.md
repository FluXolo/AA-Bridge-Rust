# Private Release Signing Setup for rustAAbridge

By default, GitHub Actions release builds sign APKs with `app/debug.keystore` whenever no `RELEASE_KEYSTORE_*` repository secrets are set.
Because `rustAAbridge` includes signature-verified silent updates (when Shizuku is enabled), signing with your own private keystore ensures only builds signed by **your** private key can update an installed APK.

> [!NOTE]
> Switching from `debug.keystore` to a newly generated private keystore changes the APK signing certificate, so you will need a **one-time uninstall and reinstall** on your phone. Every future release signed with your private keystore will then update seamlessly in-place.

## 1. Generate Your Private Keystore (Locally)

Run the helper script from the repository root in PowerShell:

```powershell
.\scripts\generate-release-keystore.ps1
```

This creates:
- `release.keystore` (gitignored — back it up safely offline, never commit it!)
- `keystore.properties` (gitignored — used for local `./gradlew assembleRelease`)

## 2. Add the 4 GitHub Repository Secrets

Open your GitHub repository → **Settings → Secrets and variables → Actions → New repository secret** and add:

| Secret Name | Value |
|---|---|
| `RELEASE_KEYSTORE_BASE64` | Base64 output printed by `generate-release-keystore.ps1` |
| `RELEASE_KEYSTORE_PASSWORD` | Your keystore password |
| `RELEASE_KEY_ALIAS` | Key alias (default: `rustaabridge`) |
| `RELEASE_KEY_PASSWORD` | Your key password |

Once added, `.github/workflows/release.yml` automatically signs all release APKs (`universal`, `arm64-v8a`, `x86_64`) with your private key.
