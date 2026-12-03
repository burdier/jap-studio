# Publishing Jap Studio on Flathub (and Bazzite Store)

Once accepted on **Flathub**, `dev.sevenpitch.jap` automatically appears in **Bazzite Store (Bazaar)**, **Discover (KDE)**, **GNOME Software**, and **flathub.org**.

## 1. Prerequisites (one-time)

1. **Make the `burdier/jap-studio` repository public** (on GitHub → Settings → Danger Zone → Change visibility → Public) and add the `LICENSE` file (GPL-3.0-or-later) at the repository root so it matches `<project_license>` in `dev.sevenpitch.jap.metainfo.xml`.
2. **Ensure the `v0.8.0` tag** points to the final commit and update `commit:` in `packaging/flatpak/dev.sevenpitch.jap.yml`.
3. **Regenerate `cargo-sources.json`** from the latest `Cargo.lock`:
   ```bash
   bash packaging/flatpak/generate-cargo-sources.sh
   ```

## 2. Validate metadata locally before opening the PR

```bash
desktop-file-validate packaging/flatpak/dev.sevenpitch.jap.desktop
appstreamcli validate --strict packaging/flatpak/dev.sevenpitch.jap.metainfo.xml
```

To test the full build inside the Flatpak sandbox (optional, but recommended):

```bash
flatpak install -y flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 org.freedesktop.Sdk.Extension.rust-stable//25.08
flatpak run org.flatpak.Builder --force-clean --sandbox --user --install --install-deps-from=flathub --ccache --mirror-screenshots-url=https://dl.flathub.org/media/ builddir packaging/flatpak/dev.sevenpitch.jap.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest packaging/flatpak/dev.sevenpitch.jap.yml
```

## 3. Submit the Pull Request to Flathub

1. Fork https://github.com/flathub/flathub (**uncheck** "Copy the master branch only" so the `new-pr` branch is included).
2. Create a new branch from `new-pr` (for example, `dev.sevenpitch.jap`).
3. Copy these files into the root of your fork:
   - `packaging/flatpak/dev.sevenpitch.jap.yml` → `dev.sevenpitch.jap.yml`
   - `packaging/flatpak/cargo-sources.json` → `cargo-sources.json`
   - `packaging/flatpak/flathub.json` → `flathub.json`
4. Open a PR against the **`new-pr`** branch of `flathub/flathub` titled `Add dev.sevenpitch.jap`.
   - In the PR description, include the permission justifications (Flathub reviewers always ask for these):
     - `--filesystem=xdg-music` and `--filesystem=xdg-documents`: read sample libraries and save/export DAW audio projects.
     - `--filesystem=~/.vst3:ro` and `--filesystem=~/.clap:ro`: load user-installed VST3/CLAP audio plugins in read-only mode.
     - `--share=network`: live P2P collaboration over Iroh QUIC / Loro CRDT.
5. The `@flathubbot` bot will automatically build the package and run `flatpak-builder-lint`.

## 4. Verify your domain (`jap.sevenpitch.dev`) for the Verified badge

Once the PR is approved, go to https://flathub.org/developer-portal, request verification for **`dev.sevenpitch.jap`**, and publish the token Flathub provides at:

- `https://jap.sevenpitch.dev/.well-known/org.flathub.VerifiedApps.txt` (simply add it to `landing/.well-known/org.flathub.VerifiedApps.txt` and deploy to Cloudflare).
