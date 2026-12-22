# NodeDesk website

The public site lives at https://berkkarabacak.github.io/nodedesk/. Pages deploys the contents of `dist` on pushes to `main` that touch `website/`.

Run `npm ci`, `npm run dev` and `npm run build` in this directory. The site uses React, TypeScript, Tailwind's base styles, Lucide and Vite. Asset URLs must work under the project subdirectory.

The Windows preview has a pinned release URL in `src/pages/Home.tsx` because the stable GitHub release points to an older installer. Verify installer and checksum filenames on GitHub before changing the URL. Keep the root README in sync. Linux and macOS link separately to the most recent release for those systems.

The setup guide opens Windows RDP by default. Use `?mode=voice#setup` for hands-free commands and `?mode=mine#setup` for the Tailscale and Moonlight path. Test the mobile menu, installer links, app tour, FAQs and the role switch. The Share with a friend button copies `?help=1#setup` on the public site. It shares public setup instructions only. The screenshots are taken from the desktop app's browser preview with simulated devices.
