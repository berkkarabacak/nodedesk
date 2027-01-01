# NodeDesk website

The public site is at https://berkkarabacak.github.io/nodedesk/. `sh website/publish.sh` builds it and uploads the contents of `dist` to the branch `gh-pages`, which GitHub Pages shows. No build server is needed. The same script builds [`apps/web`](../apps/web/) and puts it into the folder `control`: https://berkkarabacak.github.io/nodedesk/control/. What that needs is in [the development page](../docs/development.md#the-browser-page).

Run `npm ci`, `npm run dev` and `npm run build` in this folder. The site uses React, TypeScript, Tailwind's base styles, Lucide and Vite. Addresses of pictures and scripts must work below `/nodedesk/`.

**Publish the release first, then this site.** `version` in [`src/pages/Home.tsx`](src/pages/Home.tsx) decides which files the page offers. If that release does not exist yet, every download link is broken.

| Address | What it opens |
| --- | --- |
| `/#setup` | Connect from the phone |
| `/?mode=pc#setup` | Connect from another PC |
| `/?mode=voice#setup` | Voice control |

Check the menu on a phone-sized window, the download links, the three guides and the questions. The texts follow [the wording rules](../docs/one-app.md#rules): no name of another product except Windows, Android and Google.

`public/relay.json` is for people who still use version 1.8. Version 2 does not read it. `public/share.png` is the picture that messengers show for the link.
