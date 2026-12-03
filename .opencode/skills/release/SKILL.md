---
name: release
description: CI and release for myshared - GitHub Actions verify matrix, Linux system packages for Tauri, tauri-action release workflow producing installers for Windows/macOS/Linux, optional code signing secrets. Load for .github/workflows tasks.
---

# CI and release

## Linux packages needed to build the Tauri app (Ubuntu 22.04+)

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

## ci.yml (shape)

```yaml
name: CI
on:
  push: { branches: [main] }
  pull_request:
jobs:
  verify:
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-22.04, macos-14, windows-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { components: "rustfmt, clippy" }
      - uses: Swatinem/rust-cache@v2
      - uses: actions/setup-node@v4
        with:
          node-version: lts/*
          cache: npm
          cache-dependency-path: app/package-lock.json
      - name: Linux packages
        if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
      - name: Verify (unix)
        if: runner.os != 'Windows'
        run: ./scripts/verify.sh
      - name: Verify (windows)
        if: runner.os == 'Windows'
        shell: pwsh
        run: ./scripts/verify.ps1
```

## release.yml (shape)

```yaml
name: Release
on:
  push: { tags: ["v*"] }
  workflow_dispatch:
permissions:
  contents: write
jobs:
  app:
    strategy:
      fail-fast: false
      matrix:
        include:
          - { os: ubuntu-22.04, args: "" }
          - { os: macos-14, args: "--target universal-apple-darwin" }
          - { os: windows-latest, args: "" }
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: ${{ matrix.os == 'macos-14' && 'aarch64-apple-darwin,x86_64-apple-darwin' || '' }}
      - uses: Swatinem/rust-cache@v2
      - uses: actions/setup-node@v4
        with: { node-version: lts/*, cache: npm, cache-dependency-path: app/package-lock.json }
      - name: Linux packages
        if: runner.os == 'Linux'
        run: sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
      - run: npm ci
        working-directory: app
      - uses: tauri-apps/tauri-action@v0
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          # Optional macOS signing/notarization (leave unset to build unsigned):
          APPLE_CERTIFICATE: ${{ secrets.APPLE_CERTIFICATE }}
          APPLE_CERTIFICATE_PASSWORD: ${{ secrets.APPLE_CERTIFICATE_PASSWORD }}
          APPLE_SIGNING_IDENTITY: ${{ secrets.APPLE_SIGNING_IDENTITY }}
          APPLE_ID: ${{ secrets.APPLE_ID }}
          APPLE_PASSWORD: ${{ secrets.APPLE_PASSWORD }}
          APPLE_TEAM_ID: ${{ secrets.APPLE_TEAM_ID }}
        with:
          projectPath: app
          tagName: ${{ github.ref_name }}
          releaseName: "myshared ${{ github.ref_name }}"
          releaseBody: "See the README for install instructions."
          releaseDraft: true
          prerelease: false
          args: ${{ matrix.args }}
```

Add a second job `cli` (ubuntu-22.04, macos-14, windows-latest) that runs
`cargo build --release -p myshared-cli` and uploads
`target/release/myshared-cli[.exe]` renamed with the OS
(`myshared-cli-linux-x86_64`, `myshared-cli-macos-arm64`,
`myshared-cli-windows-x86_64.exe`) using `softprops/action-gh-release@v2`
with `draft: true` and the same tag.

## Outputs (tauri `bundle.targets: "all"`)

| OS | Files |
|---|---|
| Windows | `.msi` (WiX) and `-setup.exe` (NSIS) |
| macOS | `.dmg` and `.app.tar.gz` (universal) |
| Linux | `.deb`, `.rpm`, `.AppImage` |

## Signing notes (for the README)

- Unsigned macOS apps: first launch via right-click → Open (or
  `xattr -dr com.apple.quarantine /Applications/myshared.app`).
- Unsigned Windows installers: SmartScreen "More info → Run anyway".
- Signing is optional and only activates when the secrets above exist.

## Releasing (human steps, not for the agent)

1. Bump `version` in root `Cargo.toml`, `app/package.json`, `app/src-tauri/tauri.conf.json`.
2. Commit, then `git tag v2.0.0 && git push origin v2.0.0`.
3. Review the draft release on GitHub and publish it.
