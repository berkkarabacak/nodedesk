// The pretended website of try-update.sh: hands out the files of a folder, in pieces too, the way GitHub does.
//
//   node try-update.mjs <port> <folder>
//
// A file named `slow` in the folder holds how many bytes a second it may be at most. Every request is one line of
// output: the file, and the byte it begins with.
import { once } from 'node:events'
import { createServer } from 'node:http'
import { existsSync, openSync, closeSync, readFileSync, readSync, statSync } from 'node:fs'
import { basename, join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'

const [port, folder] = process.argv.slice(2)

createServer(async (request, answer) => {
  const name = basename(new URL(request.url, 'http://here').pathname)
  const path = join(folder, name)
  if (!existsSync(path)) {
    console.log(`${name} is not there`)
    return answer.writeHead(404).end()
  }
  const size = statSync(path).size
  const from = Number(/^bytes=(\d+)-/.exec(request.headers.range ?? '')?.[1] ?? 0)
  console.log(`${name} from ${from}`)
  if (from >= size) return answer.writeHead(416, { 'content-range': `bytes */${size}` }).end()
  const head = { 'accept-ranges': 'bytes', 'content-length': size - from, etag: `"${size}-${statSync(path).mtimeMs}"` }
  answer.writeHead(from ? 206 : 200, from ? { ...head, 'content-range': `bytes ${from}-${size - 1}/${size}` } : head)
  const file = openSync(path)
  const slow = join(folder, 'slow')
  try {
    const piece = Buffer.alloc(1 << 16)
    for (let at = from; at < size && !answer.destroyed;) {
      const read = readSync(file, piece, 0, piece.length, at)
      at += read
      if (!answer.write(Buffer.from(piece.subarray(0, read)))) await once(answer, 'drain', { signal: AbortSignal.timeout(1000) }).catch(() => {})
      if (existsSync(slow)) await wait((read / Number(readFileSync(slow, 'utf8'))) * 1000)
    }
  } finally {
    closeSync(file)
    answer.end()
  }
}).listen(Number(port), '127.0.0.1', () => console.log('listening'))
