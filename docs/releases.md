# Releasing a version

A release has three files. Their names never change, because the website and people's bookmarks point to them:

- `NodeDesk-Setup-x64.exe` for Windows
- `NodeDesk-Android.apk` for Android
- `SHA256SUMS.txt` with the checksums of both

Every new version goes to the GitHub releases, with both apps and a description, because people install it from there. The newest version is always marked as **Latest**, also a preview, see [below](#latest-and-pre-release). Both apps are released together with the same version. They can talk to older versions as long as the names of the connections in [`crates/link`](../crates/link/src/lib.rs) stay the same. If a change breaks that, raise the number at the end of the name. People then read that one of their devices is too old.

## The project at Google

People sign in with Google, and that works only because NodeDesk is registered there. The project is in the Google account of the owner and costs nothing. If it is deleted or blocked, nobody can sign in any more. This is how it is made in the [Google Cloud console](https://console.cloud.google.com/):

1. Create a project and turn on the **Google Drive API** in it.
2. Under **Google Auth Platform**, choose the audience **External**, the name NodeDesk, and an e-mail address for questions. Everybody who signs in can see this address.
3. Under **Data Access**, add only `https://www.googleapis.com/auth/drive.appdata`. Google counts it as not sensitive, so the permission needs no review.
4. Under **Branding**, enter a home page, a privacy policy and the domain of both. [Google demands them](https://support.google.com/cloud/answer/15549049) before everybody may sign in, and it wants a proof that the domain is yours. Until this is done, leave the project in **Testing** and add your own address as a test user.
   - The website is entered since 24 December 2026: `https://berkkarabacak.github.io/nodedesk/`, `https://berkkarabacak.github.io/nodedesk/privacy.html` ([its text](../website/public/privacy.html)) and `berkkarabacak.github.io`. Both pages go online after a release (step 8 below).
   - For the proof, add the home page in [Search Console](https://search.google.com/search-console) with the same account, choose the HTML tag, and put this tag into `website/index.html`. Then let Google verify the branding. Before that, people see the address of the website in place of the name.
   - **Still open.** On 27 December 2026 Google answered again that the home page is not registered to the owner, although Search Console shows the proof. That proof covers only the path `/nodedesk/`, and [Google wants it for the whole domain](https://support.google.com/cloud/answer/13464321). So `https://berkkarabacak.github.io/` needs a proof, too: a file from Search Console in the repository of the owner's personal page. That is another repository, so it needs a yes. Then wait a day and choose **View issues → I have fixed the issues**.
   - At least one other project was refused because of its address at `github.io`. If that happens, both pages need a domain of your own. Do not make it the address of GitHub Pages: GitHub would redirect the old one, and version 1.8 refuses a redirect when it reads `relay.json`.
5. Under **Audience**, publish the app (done on 24 December 2026). As long as it says **Testing**, Google ends every sign-in after seven days and lets in only the people from a list. A sign-in from that time still ends after seven days, a new one does not.
6. Under **Clients**, make one for a **Desktop app** and download its file as `apps/desktop/src-tauri/google/client.json`. Git ignores it. For the build servers, put the same text into the secret `GOOGLE_CLIENT` of the repository.
7. Under **Clients**, make one for **Android** with the package `dev.nodedesk.app` and the SHA-1 fingerprint of the key that signs the phone app. A phone app signed with another key cannot sign in. Nothing of this client goes into the app.

Both clients must be in the same project, because the list of devices belongs to the project. A new project would start with an empty list for everybody.

## The key for updates

NodeDesk on Windows updates itself ([why and how](adr/0004-automatic-updates.md)). It runs only setup files that were signed with one key. The phone app is signed with it too, in addition to [its own key](#the-key-for-the-phone-app), so that a phone can tell which version is offered before it loads the file. Its public half is [`update.pub`](../apps/desktop/src-tauri/update.pub). The private half and its password are in the folder `NodeDesk-update-key` of the owner's Windows account, outside this repository.

This key is new since 2.1.1 (29 December 2026). The one before was only in the secrets of GitHub, where nobody can read it, and the build servers were locked. So **2.1.0 and older, and the phone apps until 2.1, refuse every version from 2.1.1 on**: they need one installation by hand. The secrets `NODEDESK_UPDATE_KEY` and `NODEDESK_UPDATE_KEY_PASSWORD` still hold the old key. Until they are replaced, `build.yml` stops when it signs.

**A version from the owner's PC:**

1. Raise the version, commit it, and run `installer/windows/build.ps1`. The file for Google (see above) must be there.
2. For the phone, run `./gradlew assembleRelease` in `apps/android`, with `NODEDESK_KEY` (the file of the permanent key) and `NODEDESK_KEY_PASSWORD` in the environment. Put the result as `NodeDesk-Android.apk` into a folder of its own, and `bash installer/app-facts.sh <file> > APP.json` beside it. The certificate in it must be the one of the permanent key.
3. `bash installer/windows/sign-here.sh <that folder>` signs both and writes `latest.json` and `latest-phone.json`, see step 7 [below](#steps). Without the folder it is for Windows only.
4. Make the release `v<version>` with both files and `SHA256SUMS.txt`, download it again and compare.
5. Put the list into the release `updates` as `latest.json`. From then on, PCs with 2.1.1 or later install it by themselves within half an hour, as soon as nobody uses them. The old list also named the phone app: without it, phones are simply offered nothing.

- Keep a second copy of the folder on a USB stick, and never put it in Git. If the key is lost, every PC needs one installation by hand.
- Whoever has the key can run programs on every PC with NodeDesk. So put both secrets into the environment `updates` (**Settings → Environments**), allow only the branch `main` there, and delete them from the secrets of the repository. Otherwise a build of any branch could read them.

## The key for the phone app

Android installs an update only if it is signed with the same key as the version before. Test builds use the debug key of the PC that built them.

The permanent key exists since 24 December 2026. The owner has it, together with its password, outside this repository. Its SHA-1 fingerprint is `1B:4F:DB:DD:A0:49:ED:E6:A2:71:39:53:A0:A6:54:9A:DD:D2:39:B7`. It was made like this, in Git Bash:

```bash
keytool -genkeypair -keystore nodedesk.jks -alias nodedesk -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 nodedesk.jks                       # the text for the secret ANDROID_KEY
keytool -list -v -keystore nodedesk.jks       # shows the SHA-1 fingerprint that Google needs, see above
```

The alias has to be `nodedesk`, and the file and the key have the same password. It goes into the secret `ANDROID_KEY_PASSWORD`. Both are secrets of the repository and not of the environment `updates`, because only the last step of publishing may use that one. Keep two copies of the file and the password outside GitHub, and never put them in Git. If the key is lost, everybody has to remove the app and install it again.

## Still to decide before everybody can use version 2

- **Registration of the phone app.** During 2027, Android will refuse apps from outside the store unless their maker [has registered](https://developer.android.com/developer-verification) the app and its key. People can still allow others in the developer settings of their phone, after a wait of one day. A free registration without an identity check covers up to 50 phones, a full one costs 25 dollars. It needs the permanent key, so that comes first.
- **A certificate for the Windows setup file.** Without it, Windows warns before the installation.

## Steps

1. **Set the version** in these places, for example `2.0.0-preview.2`. Never use a published one again.

   | File | Field |
   | --- | --- |
   | `apps/desktop/package.json` and its lock file | `version` |
   | `apps/desktop/src-tauri/Cargo.toml` and its lock file | `version` |
   | `apps/desktop/src-tauri/tauri.conf.json` | `version` |
   | `apps/android/app/build.gradle.kts` | `versionName`, and a higher `versionCode` |

2. **Write the release notes** in [`installer/windows/RELEASE.md`](../installer/windows/RELEASE.md). Say what changed for people, not in the code.
3. **Go through** [included software](upstream.md) and [testing](testing.md). The checks with real devices count. A green automatic check does not replace them.
4. **Commit.** The setup file contains the number of the commit it was built from.
5. **Build and publish.** On GitHub open **Actions → Build NodeDesk → Run workflow** on `main` and tick **Publish**. This creates a release with the three files, marks it as **Latest** and then tells the installed copies about it. They update themselves within some hours, so do step 3 before this one. Without the tick, the files are only kept with the run. If publishing stops half way, choose **Re-run failed jobs**. That works only as long as no higher version is out.
6. **Look at the [releases](https://github.com/berkkarabacak/nodedesk/releases).** The new version must have the mark **Latest**. Then **try the published files** on a PC and a phone that had the previous version. Both must still be signed in and connect.
7. **Tell the phones.** Publishing writes two lists into the release `updates`: `latest.json` with the setup file, which every copy reads, and `latest-phone.json` with the phone app too, which nobody reads. If a new version did not start on phones, it could not repair itself there. So first install the published phone app over the version before, on a simulated phone or a real one. If it starts and is still signed in, make the second list the first one, in Git Bash:

   ```bash
   gh release download updates --pattern latest-phone.json --output latest.json --clobber
   gh release upload updates latest.json --clobber
   ```

   It needs no key, because everything is signed already. The phone app reads the list only in versions that have the page **New versions**.
8. **Update the website last.** Change `version` in [`website/src/pages/Home.tsx`](../website/src/pages/Home.tsx) commit it, and run `sh website/publish.sh`. It builds the page on this PC and uploads it to the branch `gh-pages`, which GitHub Pages shows. It stops if that version is not published. A minute later run `TEST_TAG=v<version> node installer/check-download.mjs`.

If something is wrong with a version, stop the installed copies from taking it first. In Git Bash:

```bash
echo '{"version":"0.0.0","platforms":{}}' > latest.json
gh release upload updates latest.json --clobber
```

If only the phone app is wrong, upload `latest.json` without it instead: `jq 'del(.platforms.android)' latest-phone.json > latest.json`.

PCs that have fetched the setup file already forget it then. Deleting `latest.json` is not enough for that. Next, put the old version back on the website. Do not delete or replace a published release. PCs that have installed the wrong version only take a higher one, so publish that soon.

## Latest and pre-release

Mark each new version as **Latest**, so that GitHub shows the newest one on the page of the project and behind `/releases/latest`. Publishing does it by itself since 28 December 2026.

- GitHub allows only one of the two marks. A version that is marked as **Pre-release** can never be **Latest**, so leave **Pre-release** off, also for a version with `preview` in its name.
- By hand: `gh release edit v<version> --prerelease=false --latest`
- The releases `updates` and `relay-preview-…` are not versions for people. They stay **Pre-release**, so that they never become **Latest**.
- If a version was wrong, mark the last good one as **Latest** with the same command.
- NodeDesk 2 does not look at these marks. It reads `latest.json` in the release `updates`. Version 1 looks at **Latest**, but it installs nothing by itself.

## The old support server

Version 1.8 can still use the support server in [`services/relay`](../services/relay/) and [`deploy/relay`](../deploy/relay/). It has its own workflow. Version 2 does not need it. It can go when nobody uses version 1 any more.
