/**
 * Loaded before each app's script: what the example takes from sokkel-ui's packages is read from
 * the checkout's own source, so neither a build nor the age of the example's install matters.
 */
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { plugin } from 'bun'

const packages = join(process.argv[2]!, '..', '..', '..', '..', 'packages')
const exported = new Map<string, { folder: string; exports: Record<string, string | { import: string }> }>()
for (const name of readdirSync(packages)) {
    const folder = join(packages, name)
    if (!existsSync(join(folder, 'package.json'))) continue
    const own = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'))
    exported.set(own.name, { folder, exports: own.exports ?? {} })
}

plugin({
    name: 'source',
    setup(build) {
        build.onResolve({ filter: /^@winterop-com\// }, ({ path }) => {
            const [scope, name, ...rest] = path.split('/')
            const { folder, exports } = exported.get(`${scope}/${name}`)!
            const wanted = ['.', ...rest].join('/')
            for (const [key, target] of Object.entries(exports)) {
                const [head, tail] = key.split('*')
                const whole = key === wanted
                if (!whole && (tail === undefined || !wanted.startsWith(head!) || !wanted.endsWith(tail))) continue
                const built = typeof target === 'string' ? target : target.import
                const filled = whole ? built : built.replace('*', wanted.slice(head!.length, wanted.length - tail!.length))
                const source = join(folder, filled.replace('./dist/', './src/').replace(/\.js$/, ''))
                for (const end of ['.ts', '.tsx', '']) if (existsSync(source + end)) return { path: source + end }
            }
            throw new Error(`sokkel-ui has no ${path}`)
        })
    },
})
