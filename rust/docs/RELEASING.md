# Releasing

1. Bump the version in `Cargo.toml` (`[workspace.package]`), `apps/web/package.json` and
   `apps/desktop/src-tauri/tauri.conf.json`.
2. Update `CHANGELOG.md`, commit, tag `vX.Y.Z`, push the tag.
3. `.github/workflows/rust-windows-build.yml` builds the frontend, runs the Rust tests, builds
   NSIS + MSI bundles, zips the portable build and attaches everything to the release.

## Signing

- Authenticode: set `WINDOWS_CERTIFICATE` (base64 PFX) and
  `WINDOWS_CERTIFICATE_PASSWORD`. Without them the build is unsigned and the release notes
  must say so.
- Updates: sign `latest.json` and artifacts with the project Ed25519 key; publish the
  signatures and set `KAAL_UPDATE_PUBKEY` to the matching public key.

## Checklist

- [ ] Fresh Windows 11 VM: install, wizard, provider, one streamed turn.
- [ ] Upgrade keeps the database.
- [ ] Uninstall removes the app and offers (not forces) data removal.
- [ ] Portable archive runs uninstalled.
- [ ] Tests green, installers attached.
