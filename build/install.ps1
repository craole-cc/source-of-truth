# Install Source of Truth on this machine and open the vault setup wizard.
#
# PowerShell twin of install.sh: the same thin glue (parse choices, export
# them as VAULT_SETUP_*, clone or pull, hand off to the Rust binaries).
# Everything substantive stays in Rust - the interactive terminal setup
# (`cli --setup`) and the app launcher (`xtask --bin web`, which is what
# build/web.sh execs on POSIX systems) - so the platforms cannot drift
# apart in behavior, only in this bootstrap layer.
param(
    [string]$Name = "",
    [string]$Path = "",
    [ValidateSet("", "local", "clone", "github", "gitlab", "drive")]
    [string]$Source = "",
    [ValidateSet("", "auto", "yes", "no")]
    [string]$Seed = "",
    [string]$Url = "",
    [string]$Owner = "",
    [string]$Namespace = "",
    [string]$Repository = ""
)

$ErrorActionPreference = "Stop"

$repoUrl = "https://github.com/craole-cc/source-of-truth.git"
$dest = if ($env:VAULT_HOME) { $env:VAULT_HOME } else { Join-Path $HOME "source-of-truth" }

function Invoke-Checked {
    param([string]$FilePath, [string[]]$ArgumentList)
    & $FilePath @ArgumentList
    if ($LASTEXITCODE -ne 0) {
        throw "$FilePath exited with code $LASTEXITCODE"
    }
}

# Hand the choices to the setup prompts; unset choices keep defaults.
if ($Name) { $env:VAULT_SETUP_NAME = $Name }
if ($Source) { $env:VAULT_SETUP_SOURCE = $Source }
if ($Seed) { $env:VAULT_SETUP_SEED = $Seed }
if ($Url) { $env:VAULT_SETUP_URL = $Url }
if ($Owner) { $env:VAULT_SETUP_OWNER = $Owner }
if ($Namespace) { $env:VAULT_SETUP_NAMESPACE = $Namespace }
if ($Repository) { $env:VAULT_SETUP_REPOSITORY = $Repository }
if ($Path) {
    $env:VAULT_SETUP_PATH = $Path
} elseif ($Source -eq "drive") {
    $folder = if ($Name) { $Name } else { "notes" }
    $driveRoot = Join-Path (Join-Path (Join-Path $HOME "Google Drive") "My Drive") $folder
    $env:VAULT_SETUP_PATH = $driveRoot.ToString()
}

# Supplied choices mean "set up a vault with these defaults": run the
# interactive terminal setup with them (the console is the terminal on
# Windows, so no /dev/tty redirection is needed). Without choices, the
# app launch below still prompts in the terminal when the selected
# vault is missing, and otherwise opens the already-configured vault.
$setupRequested = [bool]($Name -or $Path -or $Source -or $Seed -or $Url -or $Owner -or $Namespace -or $Repository)

if (Test-Path (Join-Path $dest ".git")) {
    Invoke-Checked git @("-C", $dest, "pull", "--quiet", "--ff-only")
} else {
    Invoke-Checked git @("clone", "--quiet", $repoUrl, $dest)
}

Push-Location $dest
try {
    $env:PRJ_ROOT = $dest

    if ($setupRequested) {
        Invoke-Checked cargo @("run", "--quiet", "--locked", "-p", "cli", "--", "--setup")
    }

    Invoke-Checked cargo @("run", "--quiet", "--locked", "-p", "xtask", "--bin", "web", "--", "--browser")
} finally {
    Pop-Location
}
