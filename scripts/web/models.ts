/**
 * What the web's models modules give: see `../web.ts`. The clock and the timers are held, the
 * backend answers at once (its 150 ms are made up), and every microtask runs between two timers.
 * Without a run it gives the data; with one, what that run of `inputs.json` came to.
 */
import { plugin } from 'bun'

const [SRC, INPUTS, RUN] = process.argv.slice(2)
const inputs = JSON.parse(await Bun.file(INPUTS!).text())

// --- The clock and the timers, moved by hand ------------------------------------------------------
let now: number = inputs.now
interface Timer {
    at: number
    seq: number
    fn: () => void
    every?: number
}
let timers: Timer[] = []
let seq = 0
const setTimer = (fn: () => void, ms?: number) => {
    seq += 1
    timers.push({ at: now + Math.max(0, ms ?? 0), seq, fn })
    return seq
}
const setEvery = (fn: () => void, ms: number) => {
    seq += 1
    timers.push({ at: now + ms, seq, fn, every: ms })
    return seq
}
const clearTimer = (id: number | undefined) => {
    timers = timers.filter((timer) => timer.seq !== id)
}
const realImmediate = setImmediate
Date.now = () => now
const RealDate = Date
globalThis.Date = class extends RealDate {
    constructor(...args: any[]) {
        if (args.length === 0) super(now)
        else super(...(args as []))
    }
    static now() {
        return now
    }
} as DateConstructor

const kept = new Map<string, string>()
let hash = '#/'
let went: string[] = []
const location = {
    href: 'http://localhost:5173/#/',
    get hash() {
        return hash
    },
    set hash(next: string) {
        hash = next.startsWith('#') ? next : `#${next}`
        went.push(next)
    },
    replace: (next: string) => went.push(`replace ${next}`),
    reload: () => went.push('reload'),
}
Object.assign(globalThis, {
    setTimeout: setTimer,
    clearTimeout: clearTimer,
    setInterval: setEvery,
    clearInterval: clearTimer,
    window: {
        location,
        innerWidth: 1440,
        setTimeout: setTimer,
        clearTimeout: clearTimer,
        addEventListener: () => {},
        removeEventListener: () => {},
        matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
    },
    document: {
        head: null,
        body: { style: {}, appendChild() {}, append() {} },
        documentElement: { style: { setProperty() {} }, dataset: {}, classList: { add() {}, remove() {}, toggle() {} } },
        createElement: () => ({ style: {} }),
        querySelector: () => null,
        addEventListener: () => {},
        removeEventListener: () => {},
        visibilityState: 'visible',
    },
    localStorage: {
        getItem: (key: string) => kept.get(key) ?? null,
        setItem: (key: string, value: string) => void kept.set(key, value),
        removeItem: (key: string) => void kept.delete(key),
        key: (index: number) => [...kept.keys()][index] ?? null,
        get length() {
            return kept.size
        },
    },
})
// A change refused while nobody waits for it, as the engines leave some, is not the run's end.
process.on('unhandledRejection', () => {})

/** Every microtask queued, and those they queue, run. */
const settle = () => new Promise<void>((done) => realImmediate(done))
async function advance(to: number) {
    for (;;) {
        await settle()
        timers.sort((a, b) => a.at - b.at || a.seq - b.seq)
        const next = timers[0]
        if (next === undefined || next.at > to) break
        now = next.at
        if (next.every === undefined) timers.shift()
        else next.at += next.every
        next.fn()
    }
    now = Math.max(now, to)
    await settle()
}

let made = 0
function collection(name: string, seed: () => any[]) {
    let rows: any[] | undefined
    const listeners = new Set<(rows: any[]) => void>()
    const get = () => (rows ??= seed())
    const save = (next: any[]) => { rows = next; for (const one of listeners) one([...next]) }
    return {
        list: () => Promise.resolve([...get()]),
        create: (fields: any, id?: string) => { made += 1; const row = { ...fields, id: id ?? `${name}-${made}` }; save([row, ...get()]); return Promise.resolve(row) },
        insert: (added: any[]) => { save([...added, ...get()]); return Promise.resolve([...added]) },
        update: (id: string, patch: any) => {
            const found = get().find((row) => row.id === id)
            if (found === undefined) return Promise.reject(new Error(`No ${name} with the id ${id}.`))
            const row = { ...found, ...(typeof patch === 'function' ? patch(found) : patch) }
            save(get().map((one) => (one.id === id ? row : one)))
            return Promise.resolve(row)
        },
        remove: (id: string) => { save(get().filter((row) => row.id !== id)); return Promise.resolve() },
        subscribe: (listener: any) => { listeners.add(listener); return () => listeners.delete(listener) },
        now: get,
    }
}
plugin({ name: 'backend', setup(build) {
    build.module('tidevann-shared/backend', () => ({ exports: { collection, configureDemo() {}, useCollection() {} }, loader: 'object' }))
} })

const chat = await import(`${SRC}/engine/chat.ts`)
const downloads = await import(`${SRC}/engine/downloads.ts`)
const runner = await import(`${SRC}/engine/runner.ts`)
const stream = await import(`${SRC}/engine/stream.ts`)
const generate = await import(`${SRC}/engine/generate.ts`)
const backend = await import(`${SRC}/data/backend.ts`)
const catalog = await import(`${SRC}/data/catalog.ts`)
const seed = await import(`${SRC}/data/seed.ts`)
const disk = await import(`${SRC}/data/disk.ts`)
const format = await import(`${SRC}/data/format.ts`)
const actions = await import(`${SRC}/actions.tsx`)

const out: any = {}
if (RUN === undefined) {
    const library = seed.seedModels()
    const strip = (rows: any[]) => rows.map(({ id, ...rest }) => ({ ...rest, messages: rest.messages.map(({ id, ...one }: any) => one) }))
    out.catalog = catalog.CATALOG
    out.quants = Object.entries(catalog.QUANTS)
    out.models = library
    out.memory = library.map(seed.memoryOf)
    out.conversations = strip(seed.seedConversations(library))
    out.comparisons = seed.seedComparisons(library)
    out.loaded = seed.seedLoaded(library)
    out.runner = seed.seedRunner()[0]
    out.events = seed.seedEvents()
    out.files = catalog.CATALOG.flatMap((entry: any) => entry.variants.map((v: any) => [catalog.modelId(entry.name, v.quant), ...catalog.filesOf(entry, v).map((f: any) => `${f.name} ${f.size} ${f.role}`)]))
    out.queries = []
    for (const [text, source, format] of inputs.queries) {
        const from = now
        let found: any
        catalog.searchCatalog({ text, source, format }).then((all: any[]) => (found = { ids: all.map((one) => one.id), took: now - from }))
        await advance(now + 5000)
        out.queries.push(found)
    }
    now = inputs.now
    out.plans = inputs.plans.map((one: any) => generate.plan({ ...one, model: library.find((m: any) => m.id === one.model) }))
    out.titles = inputs.titles.map(generate.titleOf)
    out.tokens = inputs.titles.map(generate.tokens)
    out.pieces = inputs.titles.map(generate.pieces)
    out.bytes = inputs.bytes.map(format.bytes)
    out.speeds = inputs.bytes.map(format.speed)
    out.contexts = inputs.contexts.map(format.context)
    out.params = inputs.params.map(format.params)
    out.counts = inputs.counts.map(([n, noun]: any) => format.counted(n, noun))
    out.seconds = inputs.seconds.map((n: any) => format.remaining(n ?? Infinity))
    out.uptimes = inputs.uptimes.map(format.uptime)
    out.days = inputs.moments.map(format.day)
    out.clocks = inputs.moments.map(format.clock)
    out.roots = inputs.roots.map((root: string) => [disk.validRoot(root), disk.diskOf(root), disk.pathOf(root, library[0])])
    out.usage = disk.usageOf('/Volumes/models', library, [])
    out.defaults = backend.prefs.now()[0]
    out.views = backend.views.now()
} else {
    const steps = inputs.runs[Number(RUN)].steps
    runner.startRunnerEngine()
    downloads.startDownloadEngine()
    await settle()
    const fails: string[] = []
    const hear = (promise: any) => Promise.resolve(promise).catch((error: Error) => fails.push(error.message))
    downloads.onPulled((one: any) => fails.push(`pulled ${one.name} ${one.quant}`))
    let fresh = 'new'
    let last: any = {}
    let seen = backend.events.now().length
    const place = (id: string) => { const all = backend.conversations.now(); return all.length - 1 - all.findIndex((one: any) => one.id === id) }
    const cmp = (id: string) => { const all = backend.comparisons.now(); return all.length - 1 - all.findIndex((one: any) => one.id === id) }
    const named = (key: string) => {
        const [kind, id, a, b] = key.split(':')
        if (kind === 'cmp') return `cmp:${cmp(id)}:${a}`
        const talk = backend.conversations.now().find((one: any) => one.id === id)
        return `chat:${place(id)}:${talk.messages.findIndex((one: any) => one.id === a)}:${b}`
    }
    const talks = () => backend.conversations.now().map(({ id, ...one }: any) => ({ ...one, messages: one.messages.map(({ id, ...rest }: any) => rest) }))
    const noId = (rows: any[]) => rows.map(({ id, ...one }) => one)
    const said: any[] = []
    let watched = ''
    const watch = () => {
        for (const [key, one] of Object.entries<any>(stream.live.get())) {
            const line = [named(key), one.phase, one.output, one.reasoning.length, one.text.length]
            const text = JSON.stringify(line)
            if (!watchedLines.has(line[0] as string) || watchedLines.get(line[0] as string) !== text) { watchedLines.set(line[0] as string, text); said.push([now - inputs.now, ...line]) }
        }
        for (const key of [...watchedLines.keys()]) if (!Object.keys(stream.live.get()).some((one) => named(one) === key)) { watchedLines.delete(key); said.push([now - inputs.now, key, 'gone']) }
    }
    const watchedLines = new Map<string, string>()
    const msg = (id: string, index: number) => backend.conversations.now().find((one: any) => one.id === id).messages.filter((one: any) => one.role === 'assistant')[index - 1]?.id
    const ask = (id: string, index: number) => backend.conversations.now().find((one: any) => one.id === id).messages.filter((one: any) => one.role === 'user')[index]?.id
    const talk = (id: string) => (id === 'new' ? fresh : id)
    const compared = (at: number) => { const all = backend.comparisons.now(); return all[at].id }
    const modelOf = (id: string) => backend.models.now().find((one: any) => one.id === id)
    out.snaps = []
    for (const [op, a, b, c] of steps) {
        if (op === 'wait') await advance(now + a)
        else if (op === 'watch') { const until = now + a; while (now < until) { watch(); await advance(Math.min(until, now + 5)) } watch() }
        else if (op === 'send') hear(chat.send(talk(a), b, c))
        else if (op === 'start') { const made = await chat.startConversation(modelOf(a)); fresh = made.id }
        else if (op === 'stop') chat.stopConversation(talk(a))
        else if (op === 'regenerate') hear(chat.regenerate(talk(a), msg(talk(a), b)))
        else if (op === 'version') chat.showVersion(a, msg(a, b), c)
        else if (op === 'feedback') chat.giveFeedback(a, msg(a, b), c ?? undefined)
        else if (op === 'react') chat.react(a, ask(a, b), c, 'thumbs up')
        else if (op === 'settings') chat.setSettings(a, b)
        else if (op === 'prefs') await backend.prefs.update('prefs', a)
        else if (op === 'delete') await actions.deleteModels(a.map(modelOf), backend.models.now(), backend.prefs.now()[0].defaultModel)
        else if (op === 'compare') await chat.compare(a, b, c, steps.find((one: any) => one[1] === a)[4])
        else if (op === 'stopColumn') chat.stopColumn(compared(a), b)
        else if (op === 'stopComparison') chat.stopComparison(compared(a))
        else if (op === 'rerun') await chat.rerunColumn(compared(a), b)
        else if (op === 'pull') { const entry = catalog.entryOf(a); const variant = entry.variants.find((one: any) => one.quant === b); if (!variant) throw new Error(`${a} ${b}: ${entry.variants.map((v: any) => v.quant)}`); await hear(downloads.pull(entry, variant)) }
        else if (op === 'pullAll') { for (const entry of catalog.CATALOG) for (const variant of entry.variants) await hear(downloads.pull(entry, variant)) }
        else if (['pause', 'resume', 'cancel', 'retry'].includes(op)) await downloads[`${op}Pull`](backend.downloads.now()[a].id)
        else if (op === 'clear') await downloads.clearEnded()
        else if (op === 'load') hear(runner.ensureLoaded(modelOf(a)))
        else if (op === 'unload') await runner.unloadModel(a)
        else if (op === 'startRunner') hear(runner.startRunner())
        else if (op === 'stopRunner') hear(runner.stopRunner())
        else if (op === 'probe') { const up = backend.runner.now()[0].status === 'up'; setTimer(() => backend.log(up ? 'info' : 'warn', 'runner', up ? 'probe: the runner answered in 3 ms' : 'probe: no answer from runner.example.org:8400'), 600) }
        else if (op === 'snap') {
            const events = backend.events.now()
            const now_: any = {
                now: now - inputs.now,
                runner: backend.runner.now()[0],
                loaded: backend.loaded.now(),
                downloads: noId(backend.downloads.now()),
                live: Object.fromEntries(Object.entries(stream.live.get()).map(([key, one]) => [named(key), one])),
                talks: talks(),
                comparisons: noId(backend.comparisons.now()),
                models: backend.models.now().map((one: any) => [one.id, one.used, one.added]),
                prefs: backend.prefs.now()[0],
            }
            const snap: any = { events: events.slice(0, events.length - seen).map((one: any) => `${one.time - inputs.now} ${one.level} ${one.source} ${one.text}`) }
            seen = events.length
            for (const [key, value] of Object.entries(now_)) { const text = JSON.stringify(value); if (last[key] !== text) snap[key] = JSON.parse(text); last[key] = text }
            out.snaps.push(snap)
        } else throw new Error(op)
        await settle()
        if (op !== 'watch' && op !== 'wait') watch()
    }
    out.watched = said
    out.told = fails
}
process.stdout.write(JSON.stringify(out))
