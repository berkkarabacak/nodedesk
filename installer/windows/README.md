# The Windows setup file

`NodeDesk-Setup-x64.exe` installs NodeDesk for one person, without administrator rights. Only the switch **Control programs that run as administrator** in NodeDesk needs them, once. Uninstalling removes what it made, and Windows asks once more for that. It contains everything NodeDesk needs, including voice control. Only a PC without the browser runtime of Windows, which Windows 11 always has, downloads that one part from Microsoft.

## Build it

You need 64-bit Windows, a Git checkout and the [tools for the PC app](../../docs/development.md). From the root of the repository:

```powershell
Push-Location apps/desktop; npm ci; Pop-Location
./installer/windows/build.ps1
```

The result is in `installer/windows/dist`: the setup file, its checksum, its version and the release notes.

| File | Purpose |
| --- | --- |
| [`build.ps1`](build.ps1) | Collects everything, builds the setup file and checks it |
| [`voice.ps1`](voice.ps1) | Downloads the speech parts, compares their checksums and compiles the voice helper. With `-SelfTest` it also tries it, without a sound |
| [`speech.ps1`](speech.ps1) | Downloads what turns speech into text and the virtual microphone, compares their checksums and builds the program for the first one. `NODEDESK_DOWNLOADS` can name a folder with files that were loaded before |
| [`bundle.json`](bundle.json), [`hooks.nsh`](hooks.nsh), [`english.nsh`](english.nsh), [`side.bmp`](side.bmp) | What the setup does, says and shows |
| [`SOURCES.txt`](SOURCES.txt), [`Voice-Apache-2.0.txt`](Voice-Apache-2.0.txt) | Come with the setup, together with the licences of all libraries |
| [`RELEASE.md`](RELEASE.md) | Release notes for the PC and the phone |

`build.ps1 -SmokeTest` also installs NodeDesk, starts, updates and removes it. It refuses to do that anywhere but on a build server of GitHub.

## What an update does

NodeDesk fetches newer versions by itself and runs this setup without a window as soon as nobody uses NodeDesk ([how](../../docs/adr/0004-automatic-updates.md)). [`sign-update.sh`](sign-update.sh) signs the setup file for that. You can also run a newer setup file by hand.

The setup closes NodeDesk, which says goodbye to a connected device, and replaces it. The folder `payload` is emptied first, so nothing of an older version stays. If NodeDesk was running, it starts again by itself. So you can update a PC from afar: the picture stops for a moment and comes back.

Devices and settings stay, unless a person removes NodeDesk and chooses to delete them too. The setup adds no rule to the Windows firewall. NodeDesk needs none, because all its connections start from the inside.

See [releasing a version](../../docs/releases.md) for the steps around it.
