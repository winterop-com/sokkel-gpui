/**
 * The resolved tokens and the English words from sokkel-design's main, fetched from GitHub into a
 * clone under `target`, and copied into the core crate.
 *
 *   bun scripts/design.ts            copy them in
 *   bun scripts/design.ts --check    fail when the copies are not sokkel-design's
 *
 *   SOKKEL_DESIGN_REMOTE   where to fetch from, such as a checkout beside this one
 */
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const clone = join(root, 'target', 'sokkel-design')
const remote = process.env.SOKKEL_DESIGN_REMOTE ?? 'https://github.com/winterop-com/sokkel-design.git'
const copies = [
    ['tokens/tokens.resolved.json', 'tokens.resolved.json'],
    ['messages/en.json', 'messages-en.json'],
    ['vendor/json-schema-2020-12.json', 'json-schema-2020-12.json'],
]
const git = (...args: string[]) => execFileSync('git', ['-C', clone, ...args], { encoding: 'utf8' }).trim()

if (!existsSync(clone)) execFileSync('git', ['init', '-q', clone])
git('fetch', '-q', '--depth', '1', remote, 'main')
const head = git('rev-parse', '--short', 'FETCH_HEAD')
let stale = false
for (const [from, to] of copies) {
    const target = join(root, 'crates', 'core', 'tokens', to)
    const theirs = execFileSync('git', ['-C', clone, 'show', `FETCH_HEAD:${from}`], { maxBuffer: 1 << 28 })
    if (!process.argv.includes('--check')) {
        writeFileSync(target, theirs)
    } else if (!existsSync(target) || !readFileSync(target).equals(theirs)) {
        console.error(`crates/core/tokens/${to} is not sokkel-design's ${from} at ${head}: run make tokens`)
        stale = true
    }
}
if (stale) process.exit(1)
console.log(`the tokens and the words are sokkel-design's at ${head}`)
