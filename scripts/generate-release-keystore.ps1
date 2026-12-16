<#
Generates a private Android release keystore locally (never committed to git),
creates gitignored `keystore.properties` for local Gradle release builds,
and prints the Base64 secret value + GitHub Secrets names needed by `.github/workflows/release.yml`.
#>
param(
    [string]$KeystorePath = "release.keystore",
    [string]$Alias = "rustaabridge",
    [string]$StorePassword = "",
    [string]$KeyPassword = ""
)

$ErrorActionPreference = "Stop"

if (-not (Get-Command keytool -ErrorAction SilentlyContinue)) {
    Write-Error "JDK 'keytool' not found in PATH. Install JDK 17+ or add its bin directory to PATH."
    exit 1
}

if ([string]::IsNullOrWhiteSpace($StorePassword)) {
    $StorePassword = Read-Host -Prompt "Enter keystore password (at least 6 characters)"
}
if ([string]::IsNullOrWhiteSpace($KeyPassword)) {
    $KeyPassword = $StorePassword
}

if (Test-Path $KeystorePath) {
    Write-Warning "Keystore already exists at '$KeystorePath'. Refusing to overwrite."
    exit 1
}

keytool -genkeypair `
    -v `
    -keystore $KeystorePath `
    -alias $Alias `
    -keyalg RSA `
    -keysize 4096 `
    -validity 10000 `
    -storetype PKCS12 `
    -storepass $StorePassword `
    -keypass $KeyPassword `
    -dname "CN=rustAAbridge, OU=FluXolo, O=FluXolo, L=Cairo, C=EG"

$resolved = (Resolve-Path $KeystorePath).Path
$b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($resolved))

@"
storeFile=$resolved
storePassword=$StorePassword
keyAlias=$Alias
keyPassword=$KeyPassword
"@ | Set-Content -Path "keystore.properties" -Encoding UTF8

Write-Host ""
Write-Host "Keystore generated: $resolved"
Write-Host "Local keystore.properties written (gitignored)."
Write-Host ""
Write-Host "Add these 4 repository secrets in GitHub -> Settings -> Secrets and variables -> Actions:"
Write-Host "  RELEASE_KEYSTORE_ALIAS    = $Alias"
Write-Host "  RELEASE_KEYSTORE_PASSWORD = <your store password>"
Write-Host "  RELEASE_KEY_PASSWORD      = <your key password>"
Write-Host "  RELEASE_KEYSTORE_BASE64   = (printed below)"
Write-Host ""
Write-Output $b64
