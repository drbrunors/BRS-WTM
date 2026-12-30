# Install and verify BRS WTM

## MSI

Download the versioned `BRSWTM-VERSION-x64.msi` and its `.sha256` file from
[GitHub Releases](https://github.com/BRS WTM/BRS WTM/releases/latest). The MSI
installs the GUI, CLI and governor service in Program Files, adds the command
to PATH and creates a Start Menu shortcut. Windows asks for elevation.

From the download directory, set `$version` to the chosen release number.
Verify before running the installer:

```powershell
$version = Read-Host 'Release version (without v)'
$msi = "BRSWTM-$version-x64.msi"
$expected = ((Get-Content -LiteralPath "$msi.sha256" -Raw).Trim() -split '\s+')[0]
$actual = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash
if ($actual -ne $expected) { throw 'MSI checksum mismatch' }

gh attestation verify $msi --repo BRS WTM/BRS WTM `
  --signer-workflow BRS WTM/BRS WTM/.github/workflows/release.yml `
  --source-ref "refs/tags/v$version" --deny-self-hosted-runners
if ($LASTEXITCODE -ne 0) { throw 'MSI provenance verification failed' }
```

The published SHA-256 checks that the downloaded bytes match the release
checksum. The attestation additionally checks that those bytes came from the
expected workflow and tag. This step uses an authenticated GitHub CLI.
[GitHub CLI verification options](https://cli.github.com/manual/gh_attestation_verify) ·
[Historical 0.28.0 verification](release-provenance.md)

After successful verification, open the MSI or run `msiexec /i $msi`. To
upgrade the GUI, CLI and service together, close the GUI and run the new MSI.
Uninstall from **Settings → Apps**. The installer preserves configuration and
history in `%ProgramData%\BRSWTM` across upgrades and removal.

The GUI and CLI require a matching service protocol. If the installed service
is newer than the open window, close the window and reopen BRS WTM from the
installed shortcut. Update a portable copy to the matching release. If the
service is older, update the installed package. If `wtm` reports a newer
service, run `brs.exe` from the same release as the installed service.

## Portable ZIP and install script

The release also includes `brswtm-x86_64-pc-windows-msvc.zip`, its checksum and
an attestation. Substitute the ZIP name for `$msi` in the verification commands
above. Extract it and run `brswtm.exe` for portable use.

On Windows ARM64, use `brswtm-aarch64-pc-windows-msvc.zip` in the same way. It
is portable only: the MSI and `install.ps1` install the x64 build. To update,
extract the ZIP of the new release over the old folder with BRS WTM closed.

To choose install options, use the local `install.ps1` from the verified ZIP
or a reviewed checkout. The script downloads the chosen tag's ZIP and checks
it against the published SHA-256. To install the exact MSI bytes already
verified above, launch that MSI directly.

```powershell
.\install.ps1 -Version "v$version"
.\install.ps1 -DownloadOnly -Version "v$version" -InstallDir D:\Tools\BRS WTM
.\install.ps1 -FromSource .
```

The first and third commands require an elevated PowerShell. For a
script-installed copy, run `uninstall.ps1` from its installed directory.
Add `-RemoveData` only to remove saved configuration and history as well.
For a custom script installation, pass its directory with `-InstallDir`.
The script checks installation ownership before it stops services or removes
files. If native cleanup fails, it reports the error and keeps the files
available for a retry. Remove a portable copy by closing its programs and
deleting its own directory.

`-DownloadOnly` defaults to `%LOCALAPPDATA%\BRS WTM\portable`. Close programs
running from that directory before updating the portable files. Use a separate
directory for each portable copy.

A script upgrade must target the directory of the registered BRS WTM service.
`-NoService` is for a machine without a registered BRS WTM service. Use
`-DownloadOnly` for a separate copy alongside an existing installation.

## Build from source

```powershell
git clone https://github.com/BRS WTM/BRS WTM
cd BRS WTM
cargo build --locked --release --workspace
./scripts/build-hardware.ps1 -OutputDir target/release/hardware
```

The hardware helper is optional. See [hardware setup](hardware.md) for its
.NET build requirement and [Telegram](telegram.md) for custom build profiles.

## Dark or broken window

BRS WTM draws its window with OpenGL. Some old graphics drivers draw it dark,
with missing parts, or crash. BRS WTM can use the software renderer of Windows
10 and later instead. Close BRS WTM, also in the tray, and start it with:

```powershell
.\brswtm.exe --software-rendering
```

If that helps, keep it for every start, including at sign-in and as
administrator: in *Edit environment variables for your account*, add
`BRSWTM_SOFTWARE_RENDERING` with the value `1`, then sign out and in again.
Delete the variable to go back. Software rendering uses more processor time
and memory, so leave it off when the window looks right.
