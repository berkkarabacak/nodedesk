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
5. To publish from a reviewed commit on `main`, open **Actions → Windows setup preview → Run workflow** and enable **Publish a new GitHub prerelease from main**. The default run only produces an artifact. Publication creates a prerelease with the EXE and its checksum.
6. Download both files, verify their SHA-256 values, then update [the site](../website/src/pages/Home.tsx), [README](../README.md), [support guide](internet-support.md) and the tag and digest in the [public verification workflow](../.github/workflows/check-download.yml). Keep the recorded results for previous versions identifiable.
7. After Pages deploys, run **Verify published Windows download**. Confirm that the public EXE, guide paths, checksum and relay health pass. If a link is broken, restore the previous working links and matching verification values. Keep published release history intact.

## Other workflows

The [version tag workflow](../.github/workflows/release.yml) accepts numeric release tags such as `v1.5.0`. It checks the package version and creates a draft for review. Review signing, platform coverage and upgrade behavior before publishing it. A prerelease tag does not trigger the stable release workflow.

The [relay workflow](../.github/workflows/relay.yml) has its own artifact and explicit publish option. The [operator guide](../deploy/relay/README.md) explains how to change the public relay independently of the desktop release.
