# Install

One package provides both `cli-compose-text` and `git-compose-commit`.

## Homebrew

On macOS or Linux:

```sh
brew install demerphq/tap/git-compose-commit
```

## Cargo

With a Rust toolchain:

```sh
cargo install git-compose-commit --locked
```

`cargo binstall git-compose-commit` fetches a prebuilt binary instead.

## Installer script

On macOS or Linux, download the script, look it over, and run it:

```sh
curl -fLO https://github.com/demerphq/git-compose-commit/releases/download/v0.6.0/install.sh
sh install.sh v0.6.0
```

It writes to `~/.local/bin`; set `GIT_COMPOSE_COMMIT_INSTALL_DIR` to choose
another directory. On Windows, in PowerShell:

```powershell
Invoke-WebRequest https://github.com/demerphq/git-compose-commit/releases/download/v0.6.0/install.ps1 -OutFile install.ps1
./install.ps1 -Version v0.6.0
```

`-InstallDir` chooses the directory. Neither script needs administrator rights
or Rust, and both check the download's checksum. Make sure the directory is on
your `PATH`.

To upgrade, run the script for the new version with `--force`, or `-Force` in
PowerShell. Without it, neither replaces an existing program.

## What else you need

`git-compose-commit` needs Git. Branching flowcharts need Graphviz's `dot`,
for example from `brew install graphviz`. Nothing else is required.

To check the installation:

```sh
cli-compose-text --version
```
