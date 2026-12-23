# Release checklist

## Source and distribution

- `main` is the current development tree. The website deploys from `website/` on this branch.
- `preview/windows-setup` is the Windows integration branch. Run the full packaging and service checks there before promoting changes to `main`.
- Use [release tags](https://github.com/berkkarabacak/nodedesk/releases) to identify the exact source that produced a published download. The current [Windows preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) is separate from the older [1.3.0 packages](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.3.0). GitHub’s latest stable download can point to that older version.
- Ship installers and archives as GitHub Release assets. Keep generated payloads, local service state and credentials out of Git.

## Windows preview

1. Set a new preview version in `apps/desktop/package.json`, the npm lockfile, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and the Cargo lockfile. The format is `1.8.0-preview.2`, for example. Never reuse a published tag.
2. Review [upstream sources and licenses](upstream.md), the [installer inputs](../installer/windows/SOURCES.txt), [third-party notices](../THIRD_PARTY_NOTICES.md) and [release notes](../installer/windows/RELEASE.md). Keep matching component hashes in the package script, Rust code and integration workflow.
3. Check [CI](../.github/workflows/ci.yml), [Windows packaging](../.github/workflows/windows-preview.yml) and [Windows integration](../.github/workflows/personal-check.yml). Exercise [the two-PC checklist](testing.md#two-pc-check) before promoting a build for daily use.
4. Check the installed voice helper self-test, including synthesized commands, spoken stop, and a short note. Record real headset and RDP results separately.
5. To publish from a reviewed commit on `main`, open **Actions → Windows setup preview → Run workflow** and enable **Publish a new GitHub prerelease from main**. The default run only produces an artifact. Publication creates a prerelease with the EXE and its checksum, then offers it to every installed copy from 1.9 onwards. There is no way to call an update back, so finish the checks above first. To correct a bad release, publish a higher version.
6. Download both files, verify their SHA-256 values, then update [the site](../website/src/pages/Home.tsx), [README](../README.md), [support guide](internet-support.md) and the tag and digest in the [public verification workflow](../.github/workflows/check-download.yml). Keep the recorded results for previous versions identifiable.
7. After Pages deploys, run **Verify published Windows download**. Confirm that the public EXE, guide paths, checksum and relay health pass. If a link is broken, restore the previous working links and matching verification values. Keep published release history intact.

## Automatic updates

Installed Windows copies read [`latest.json`](https://github.com/berkkarabacak/nodedesk/releases/download/updates/latest.json) from the `updates` release at startup and every six hours. A newer setup file downloads in the background. It installs when NodeDesk is closed, after ten minutes without input or activity, or with **Restart now**. An open session, file transfer or voice control always comes first. [ADR 0002](adr/0002-automatic-updates.md) explains the design.

NodeDesk has to be open to find an update. The full setup file is downloaded each time, currently about 425 MB, also on a phone hotspot.

### Set up the signing key once

Publishing fails until this is done. Installed copies trust only this key, so **keep a backup of the private key and its password**. If they are lost, every laptop needs a manual installation again.

1. On your own computer, in `apps/desktop` after `npm ci`, choose a password and run `npm run tauri signer generate -- -w nodedesk-update.key`. Move both files out of the repository.
2. Copy the text of `nodedesk-update.key.pub` into [`update.pub`](../apps/desktop/src-tauri/update.pub) and commit it. This half is public.
3. In the repository on GitHub, open **Settings → Secrets and variables → Actions**. Add the text of `nodedesk-update.key` as `NODEDESK_UPDATE_KEY` and the password as `NODEDESK_UPDATE_KEY_PASSWORD`.

4. Open **Actions → Windows setup preview → Run workflow** and enable **Only test the update signing secrets**. It signs a dummy file and publishes nothing.

A build with an empty `update.pub` never updates itself.

## Other workflows

The [version tag workflow](../.github/workflows/release.yml) accepts numeric release tags such as `v1.5.0`. It checks the package version and creates a draft for review. Review signing, platform coverage and upgrade behavior before publishing it. A prerelease tag does not trigger the stable release workflow.

The [relay workflow](../.github/workflows/relay.yml) has its own artifact and explicit publish option. The [operator guide](../deploy/relay/README.md) explains how to change the public relay independently of the desktop release.
