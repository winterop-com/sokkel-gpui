/**
 * What an example's data and rules are held against: the web's own modules are run for the inputs in
 * `examples/<app>/tests/web/inputs.json`, and what they give is `data.json` beside it.
 *
 *   bun scripts/web.ts dataviz --from ../sokkel-ui           is it still what the web gives?
 *   bun scripts/web.ts dataviz --from ../sokkel-ui --write   keep what the web gives now
 *
 * `--from` is a checkout of sokkel-ui with its packages and the example installed. Its packages are
 * read from their source (`web/source.ts`), and nothing is written in it. Each app has a script in `web/`, which is given the
 * folder of the example's source and the inputs, holds the clock, and writes JSON to its output.
 * The examples without one were compared by hand.
 */
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const here = import.meta.dirname
const apps = readdirSync(join(here, 'web'))
    .map((file) => file.replace(/\.ts$/, ''))
    .filter((app) => existsSync(join(here, '..', 'examples', app)))
    .sort()

const [app = '', ...rest] = process.argv.slice(2)
const at = rest.indexOf('--from')
const from = at === -1 ? undefined : rest[at + 1]
if (!apps.includes(app) || from === undefined) {
    console.error(`bun scripts/web.ts <${apps.join(' | ')}> --from <a checkout of sokkel-ui> [--write]`)
    process.exit(2)
}
const source = join(resolve(from), 'examples', app, 'web', 'src')
if (!existsSync(join(source, '..', 'node_modules'))) {
    console.error(`no installed example at ${join(source, '..')}`)
    process.exit(2)
}
const folder = join(here, '..', 'examples', app, 'tests', 'web')
const inputs = join(folder, 'inputs.json')

/** What the app's script gives; `run` is one of the runs its inputs hold. */
async function given(...run: string[]): Promise<any> {
    const script = join(here, 'web', `${app}.ts`)
    const child = Bun.spawn([process.execPath, '--preload', join(here, 'web', 'source.ts'), script, source, inputs, ...run], {
        env: { ...process.env, TZ: 'UTC' },
        stderr: 'inherit',
    })
    const text = await new Response(child.stdout).text()
    if ((await child.exited) !== 0) process.exit(1)
    return JSON.parse(text)
}

/** Where two values first differ. The order of an object's keys is no difference. */
function difference(ours: any, webs: any, path = ''): string | undefined {
    if (typeof ours !== 'object' || typeof webs !== 'object' || ours === null || webs === null) {
        return Object.is(ours, webs) || ours === webs ? undefined : `${path}: ${JSON.stringify(ours)}, the web ${JSON.stringify(webs)}`
    }
    for (const key of new Set([...Object.keys(ours), ...Object.keys(webs)])) {
        const found = difference(ours[key], webs[key], `${path}/${key}`)
        if (found !== undefined) return found
    }
    return undefined
}

const data = await given()
if (app === 'models') {
    // each run starts from modules of its own
    const { runs } = JSON.parse(readFileSync(inputs, 'utf8'))
    data.runs = []
    for (const run of runs.keys()) data.runs.push(await given(String(run)))
}

const target = join(folder, 'data.json')
const found = existsSync(target) ? difference(JSON.parse(readFileSync(target, 'utf8')), data) : 'there is none yet'
if (found === undefined) {
    console.log(`examples/${app}/tests/web/data.json is what the web gives`)
} else if (rest.includes('--write')) {
    writeFileSync(target, `${JSON.stringify(data)}\n`)
    console.log(`written: ${found}`)
} else {
    console.error(`examples/${app}/tests/web/data.json is not what the web gives, at ${found}`)
    process.exit(1)
}
