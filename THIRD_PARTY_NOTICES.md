# Third-Party Notices

NodeDesk is built on and distributes open-source software. This file is the
canonical attribution list; it is regenerated and verified before each
release.

## Streaming stack

### Sunshine

- <https://github.com/LizardByte/Sunshine>
- License: **GPL-3.0** — © LizardByte and contributors
- Use in NodeDesk: managed host component (unmodified upstream build),
  deployed and configured by the NodeDesk installer.

### Moonlight

- <https://github.com/moonlight-stream>
- License: **GPL-3.0** — © Moonlight project contributors
- Use in NodeDesk: client protocol technology for remote desktop sessions.

NodeDesk is not affiliated with or endorsed by LizardByte or the Moonlight
project. “Sunshine” and “Moonlight” are referenced descriptively.

## Application framework

### Tauri

- <https://tauri.app> — License: Apache-2.0 / MIT

### React

- <https://react.dev> — License: MIT

### Tailwind CSS

- <https://tailwindcss.com> — License: MIT

### lucide-react (icons)

- <https://lucide.dev> — License: ISC

### snow

- <https://github.com/mcginty/snow> — Apache-2.0 or MIT. NodeDesk uses this
  Rust implementation of the Noise Protocol Framework to encrypt clipboard
  and microphone sharing in **My computers**.

## Inherited via upstream builds

Sunshine/Moonlight builds bundle components under their own licenses
(including but not limited to ffmpeg (LGPL/GPL), Opus (BSD), and
vendor encoder SDKs such as NVENC/AMF/Quick Sync wrappers). Refer to the
upstream projects' own THIRD-PARTY notices for the authoritative list.

## Optional integrations

### Tailscale

- <https://tailscale.com> — Tailscale client is **not** distributed with
  NodeDesk. With explicit approval, NodeDesk can download the Windows MSI
  directly from pkgs.tailscale.com and verify its pinned SHA-256. It uses
  the installed Tailscale CLI for authentication and device discovery. Tailscale's own terms and licenses apply to its software.

### VB-Audio VB-CABLE

- <https://vb-audio.com/Cable/> — The standard VB-CABLE Windows driver is an
  optional third-party component for receiving microphone audio on the host.
  The driver is not bundled. Built-in Windows Remote Desktop works without it. Check [VB-Audio’s licensing terms](https://vb-audio.com/Services/licensing.htm), particularly for professional use.

---

*This list must be reviewed per [docs/upstream.md](docs/upstream.md) before
every tagged release.*

## Offline voice control

- [Vosk API](https://github.com/alphacep/vosk-api) 0.3.45 and [small US English model 0.15](https://alphacephei.com/vosk/models), Apache-2.0. Model copyright 2020 Alpha Cephei Inc. The Windows setup preserves the model README and includes the [license](installer/windows/Voice-Apache-2.0.txt).
- The unmodified native DLLs come from the [Windows library distribution](https://pypi.org/project/vosk/0.3.45/). Its GCC runtimes libgcc and libstdc++ use the [GCC Runtime Library Exception](https://gcc.gnu.org/onlinedocs/libstdc++/manual/license.html) to GPLv3. The [MinGW-w64 winpthreads runtime](https://github.com/mingw-w64/mingw-w64/tree/master/mingw-w64-libraries/winpthreads) includes its own permissive license terms.
- Windows provides .NET Framework, UI Automation and the speech synthesis voice. NodeDesk does not distribute a Microsoft voice.

### MinGW-w64 winpthreads license

```text
Copyright (c) 2011 mingw-w64 project

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.


/*
 * Parts of this library are derived by:
 *
 * Posix Threads library for Microsoft Windows
 *
 * Use at own risk, there is no implied warranty to this code.
 * It uses undocumented features of Microsoft Windows that can change
 * at any time in the future.
 *
 * (C) 2010 Lockless Inc.
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without modification,
 * are permitted provided that the following conditions are met:
 *
 *
 *  * Redistributions of source code must retain the above copyright notice,
 *    this list of conditions and the following disclaimer.
 *  * Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *  * Neither the name of Lockless Inc. nor the names of its contributors may be
 *    used to endorse or promote products derived from this software without
 *    specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AN
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
 * IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT,
 * INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING,
 * BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
 * DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
 * LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE
 * OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED
 * OF THE POSSIBILITY OF SUCH DAMAGE.
 */

```
