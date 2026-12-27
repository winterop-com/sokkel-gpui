/**
 * The resolved tokens and the English words of sokkel-design, fetched from GitHub into a clone under
 * `target`, and copied into the core crate. `design.commit` records the commit that they are from.
 * Thus a new commit in sokkel-design does not make the check here fail.
 *
 * `tokens.packed` is the part of the tokens
 * that an app contains, compressed. The JSON stays beside it for review and for the tests.
 *
 * `tokens.packed` starts with the length of its first block, in four bytes with the low byte first.
 * Each block is JSON, compressed with zlib. The first block has everything but the paints. In it,
 * `paints` gives the place of each other block, after the first one, as a start and a length. Each
 * of these blocks has the paints of one theme in one scheme.
 *
 *   bun scripts/design.ts            copy them from main, and record its commit
 *   bun scripts/design.ts --check    fail when the copies are not those of the recorded commit
 *
 *   SOKKEL_DESIGN_REMOTE   where to fetch from, such as a checkout beside this one
 */
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { deflateSync, inflateSync } from 'node:zlib'

const root = resolve(import.meta.dirname, '..')
const clone = join(root, 'target', 'sokkel-design')
const remote = process.env.SOKKEL_DESIGN_REMOTE ?? 'https://github.com/winterop-com/sokkel-design.git'
const copies = [
    ['tokens/tokens.resolved.json', 'tokens.resolved.json'],
    ['messages/en.json', 'messages-en.json'],
    ['vendor/json-schema-2020-12.json', 'json-schema-2020-12.json'],
]
const git = (...args: string[]) => execFileSync('git', ['-C', clone, ...args], { encoding: 'utf8' }).trim()

type Json = Record<string, unknown>
type Paints = Record<string, Record<string, Json>>

/** The tokens as an app contains them. */
function pack(source: Json): Buffer {
    const { paints, paintSources: _, ...rest } = source
    const blocks: Buffer[] = []
    let start = 0
    const block = (value: unknown) => deflateSync(JSON.stringify(value), { level: 9 })
    const places = Object.entries(paints as Paints).map(([theme, schemes]) => {
        const own = Object.entries(schemes).map(([scheme, keys]) => {
            const packed = block(keys)
            blocks.push(packed)
            const place = [start, packed.length]
            start += packed.length
            return [scheme, place]
        })
        return [theme, Object.fromEntries(own)]
    })
    const first = block({ ...rest, paints: Object.fromEntries(places) })
    const length = Buffer.alloc(4)
    length.writeUInt32LE(first.length)
    return Buffer.concat([length, first, ...blocks])
}

/** The text of each block. Two versions of zlib can compress the same text differently. */
function texts(packed: Buffer): string[] {
    const end = 4 + packed.readUInt32LE(0)
    const first = JSON.parse(inflateSync(packed.subarray(4, end)).toString()) as { paints: Record<string, Record<string, number[]>> }
    const places = Object.values(first.paints).flatMap((schemes) => Object.values(schemes))
    const blocks = places.map(([start, length]) => inflateSync(packed.subarray(end + start, end + start + length)).toString())
    // the places depend on the compression too, so the names alone stand for them
    const names = Object.entries(first.paints).map(([theme, schemes]) => [theme, Object.keys(schemes)])
    return [JSON.stringify({ ...first, paints: names }), ...blocks]
}

/** Whether the packed file has the tokens of the JSON. */
function current(packed: string, source: Json): boolean {
    if (!existsSync(packed)) return false
    try {
        return JSON.stringify(texts(readFileSync(packed))) === JSON.stringify(texts(pack(source)))
    } catch {
        return false
    }
}

if (!existsSync(clone)) execFileSync('git', ['init', '-q', clone])
const check = process.argv.includes('--check')
const tokens = join(root, 'crates', 'core', 'tokens')
const record = join(tokens, 'design.commit')
const recorded = existsSync(record) ? readFileSync(record, 'utf8').trim() : ''
if (check && !/^[0-9a-f]{40}$/.test(recorded)) {
    console.error('crates/core/tokens/design.commit has no commit of sokkel-design: run make tokens')
    process.exit(1)
}
git('fetch', '-q', '--depth', '1', remote, check ? recorded : 'main')
const commit = git('rev-parse', 'FETCH_HEAD')
const head = commit.slice(0, 7)
let stale = false
for (const [from, to] of copies) {
    const target = join(tokens, to)
    const theirs = execFileSync('git', ['-C', clone, 'show', `FETCH_HEAD:${from}`], { maxBuffer: 1 << 28 })
    if (!check) {
        writeFileSync(target, theirs)
    } else if (!existsSync(target) || !readFileSync(target).equals(theirs)) {
        console.error(`crates/core/tokens/${to} is not sokkel-design's ${from} at ${head}: run make tokens`)
        stale = true
    }
}
const packed = join(tokens, 'tokens.packed')
const source = JSON.parse(readFileSync(join(tokens, 'tokens.resolved.json'), 'utf8')) as Json
if (!current(packed, source)) {
    if (check) {
        console.error('crates/core/tokens/tokens.packed does not have the tokens of tokens.resolved.json: run make tokens')
        stale = true
    } else {
        writeFileSync(packed, pack(source))
    }
}
if (!check) writeFileSync(record, `${commit}\n`)
if (stale) process.exit(1)
console.log(`the tokens and the words are sokkel-design's at ${head}`)
