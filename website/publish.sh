#!/bin/sh
# Builds the website with the page that controls a PC from a browser, in its folder control, and puts it online: the branch gh-pages holds only the finished files, and GitHub Pages shows it.
# No build server is needed. Run it on a clean checkout, after the version on the page is published.
set -eu
cd "$(dirname "$0")"
[ -z "$(git status --porcelain -- . ../apps/web ../apps/desktop/src ../crates)" ] || { echo "Something has changes that are not committed." >&2; exit 1; }
version=$(sed -n "s/^const version = '\(.*\)'.*/\1/p" src/pages/Home.tsx)
curl --retry 3 -fsSL -o /dev/null "https://github.com/berkkarabacak/nodedesk/releases/download/v$version/SHA256SUMS.txt" ||
  { echo "Version $version is not published yet." >&2; exit 1; }
[ -d node_modules ] || npm ci
npm run build
grep -qs '^VITE_GOOGLE_CLIENT_ID=.' ../apps/web/.env.production || { echo "The browser page has no entry at Google." >&2; exit 1; }
[ -d ../apps/web/node_modules ] || (cd ../apps/web && npm ci)
(cd ../apps/web && npm run build)
rm -rf dist/control
cp -r ../apps/web/dist dist/control

git fetch -q origin gh-pages
before=$(git rev-parse FETCH_HEAD)
GIT_INDEX_FILE=$(git rev-parse --absolute-git-dir)/pages.index
export GIT_INDEX_FILE
rm -f "$GIT_INDEX_FILE"
git --work-tree=dist add -A -f .
git update-index --add --cacheinfo "100644,$(git hash-object -w --stdin </dev/null),.nojekyll"
tree=$(git write-tree)
rm -f "$GIT_INDEX_FILE"
unset GIT_INDEX_FILE
[ "$tree" != "$(git rev-parse "$before^{tree}")" ] || { echo "The website is up to date already."; exit 0; }
git push origin "$(git commit-tree "$tree" -p "$before" -m "The website with version $version, from $(git rev-parse --short HEAD)"):refs/heads/gh-pages"
echo "Uploaded. It is online after about a minute."
