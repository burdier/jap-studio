# Flatpak Packaging and Flathub Deployment (Bazzite Store) for Elevate

This directory contains all metadata and manifests required to build **Elevate** as a Flatpak and deploy it to **Flathub** (the official store used by Bazzite and SteamOS).

---

## File Structure

- `io.github.YIAN6557.Elevate.desktop`: Desktop entry file (application menu integration).
- `io.github.YIAN6557.Elevate.metainfo.xml`: AppStream metadata (title, description, categories, and store releases).
- `io.github.YIAN6557.Elevate.svg`: Release icon featuring the coral carrot on a transparent background.
- `../../assets/icons/hay-app-icon-dev.svg`: Dev icon with development frame and background.
- `../../assets/icons/hay-app-icon-release.svg`: Standalone Release icon outside the package.
- `io.github.YIAN6557.Elevate.yml`: Main Flatpak manifest configuring permissions (Wayland, Vulkan, PipeWire/PulseAudio audio) and modules (`sfizz` + `daw-gpui`).
- `flatpak-cargo-generator.py`: Official Flatpak tool for generating Rust dependencies for the offline sandbox.
- `generate-cargo-sources.sh`: Automated script to generate `cargo-sources.json` without modifying the host system.

---

## 1. Prerequisites on Bazzite

On the Bazzite host system, install the Flatpak SDK and Rust extension:

```bash
# 1. Install Freedesktop 26.08 runtime and SDK
flatpak install flathub org.freedesktop.Platform//26.08 org.freedesktop.Sdk//26.08

# 2. Install the stable Rust extension
flatpak install flathub org.freedesktop.Sdk.Extension.rust-stable//26.08
```

For `flatpak-builder`, you can install it inside your Distrobox development container (`gpui-dev`):
```bash
distrobox enter gpui-dev -- sudo dnf install -y flatpak-builder
```
Or directly via Flatpak on the host:
```bash
flatpak install flathub org.flatpak.Builder
```

---

## 2. Local Build and Testing

1. **Generate the offline dependency manifest:**
   ```bash
   cd packaging/flatpak
   ./generate-cargo-sources.sh
   ```
   This creates `cargo-sources.json` from the current `Cargo.lock`.

2. **Build and install the app for the current user:**
   ```bash
   flatpak-builder --user --install --force-clean build-dir io.github.YIAN6557.Elevate.yml
   ```

3. **Run Elevate via Flatpak:**
   ```bash
   flatpak run io.github.YIAN6557.Elevate
   ```

---

## 3. Publishing on Flathub (Available in the Bazzite Store)

Once the repository is published on GitHub:

1. **Adjust the Application ID (if your username or app name changes):**
   - If your GitHub username differs from `YIAN6557`, rename the files by updating the prefix:
     `io.github.<your-username>.Elevate.*`
2. **Fork Flathub:**
   - Go to [github.com/flathub/flathub](https://github.com/flathub/flathub) and click **Fork**.
3. **Create a branch named after the App ID:**
   ```bash
   git checkout -b new-pr/io.github.<your-username>.Elevate
   ```
4. **Add the files:**
   Copy the `.yml`, `.metainfo.xml`, and `cargo-sources.json` files into the branch and commit them.
5. **Open a Pull Request:**
   Submit the PR to `flathub/flathub`. The Flathub bot will automatically build and validate the app on x86_64 and ARM64. Once approved and merged, it will appear in the Bazzite Store!
