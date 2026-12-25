/**
 * What the web's scene-editor modules give: see `../web.ts`. The clock is held, so a new object's
 * id is the same on every run; the hooks (`history.ts`, `play.ts`) run on React's own exports,
 * answered by the stand-in in `react.ts`.
 *
 * `newId` counts every id made over the run in a counter of its own: each part that makes ids first
 * makes a `probe` one, so the Rust side can start its count where the web's stands.
 */
import { dispatcher, mount } from './react'

const [SRC, INPUTS] = process.argv.slice(2)
const inputs = JSON.parse(await Bun.file(INPUTS!).text())
let now: number = inputs.now
Date.now = () => now
const RealDate = Date
globalThis.Date = class extends RealDate {
    constructor(...args: unknown[]) {
        if (args.length === 0) super(now)
        else super(...(args as [string]))
    }
} as DateConstructor

const model = await import(`${SRC}/model.ts`)
const { seedScenes, seedScripts } = await import(`${SRC}/seed.ts`)
const lua = await import(`${SRC}/lua.ts`)
const consoleModule = await import(`${SRC}/console.ts`)
const { answer, answerAll } = await import(`${SRC}/assistant.ts`)
const { useSceneHistory, patchThing, changedSources } = await import(`${SRC}/history.ts`)
const { usePlayer, STEP } = await import(`${SRC}/play.ts`)
const React = await import(`${SRC}/../node_modules/react/index.js`)
;(React.default ?? React).__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE.H = dispatcher

const scenes = seedScenes()
const scripts = seedScripts()
const things = scenes[0].things

// --- The model ----------------------------------------------------------------------------------
const modelOut = {
    scenes,
    scripts,
    defaultPrefs: model.DEFAULT_PREFS,
    prefabs: Object.values(model.PREFABS).map((prefab: any) => ({
        id: prefab.id,
        name: prefab.name,
        color: prefab.color,
        shapes: prefab.shapes(prefab.color),
        tinted: prefab.shapes('#123456'),
    })),
    sceneObjects: model.sceneObjects([...things, { ...things[0], id: 'hidden', visible: false }]).map((one: any) => ({
        id: one.id,
        name: one.name,
        kind: one.kind,
        position: one.position,
        rotation: one.rotation,
        scale: one.scale,
        children: one.children.length,
    })),
    freeNames: inputs.names.map((name: string) => model.freeName(name, inputs.namedThings)),
    rounds: inputs.rounds.map(model.round),
    roundVectors: inputs.vectors.map(model.roundVector),
}
const probeModel = model.newId('probe')
const made = {
    probe: probeModel,
    thingOf: inputs.prefabsMade.map(([prefab, at]: [string, number[] | null]) =>
        at === null ? model.thingOf(prefab, inputs.namedThings) : model.thingOf(prefab, inputs.namedThings, at),
    ),
    copyOf: inputs.namedThings.map((thing: any) => model.copyOf(thing, inputs.namedThings)),
}

// --- Lua ----------------------------------------------------------------------------------------
const errorOf = (error: unknown) =>
    error instanceof lua.LuaError ? { message: error.message, line: error.line } : { message: String(error), line: -1 }

const sources: string[] = [...scripts.map((one: any) => one.source), ...inputs.lua.map((one: any) => one.source)]
const poses = [...scripts.map(() => inputs.pose), ...inputs.lua.map((one: any) => one.pose ?? inputs.pose)]
const steps = [...scripts.map(() => inputs.luaSteps), ...inputs.lua.map((one: any) => one.steps ?? inputs.luaSteps)]
const luaOut = sources.map((source, index) => {
    const problem = lua.problemOf(source)
    if (problem !== undefined) return { problem: errorOf(problem) }
    const printed: string[] = []
    const pose = structuredClone(poses[index])
    const run = new lua.Run(lua.parse(source), pose, (line: string) => printed.push(line))
    let start: unknown = null
    try {
        run.start()
    } catch (error) {
        start = errorOf(error)
    }
    const startPrinted = printed.splice(0)
    const ran = (steps[index] as { dt: number; time: number }[]).map(({ dt, time }) => {
        run.time = time
        let error: unknown = null
        try {
            run.update(dt)
        } catch (caught) {
            error = errorOf(caught)
        }
        return { error, printed: printed.splice(0), pose: structuredClone(run.self) }
    })
    return { problem: null, start, startPrinted, hasUpdate: run.hasUpdate, steps: ran }
})
const locals = inputs.locals.map(([source, name, value]: [string, string, number]) => ({
    number: lua.localNumber(source, name) ?? null,
    set: lua.setLocalNumber(source, name, value),
}))

// --- The console --------------------------------------------------------------------------------
const stamps = inputs.stamps.map((ms: number) => consoleModule.stamp(new RealDate(ms)))

// --- The history ----------------------------------------------------------------------------------
function runHistory(sequence: any[]) {
    now = inputs.now
    const heard: [string, string][][] = []
    const view = mount(() => useSceneHistory(things, (changed: [string, string][]) => heard.push(changed)))
    const out: unknown[] = []
    for (const step of sequence) {
        now = inputs.now + step.at
        const history = view.current()
        heard.length = 0
        if (step.op === 'patch') history.apply((now: any[]) => patchThing(now, step.id, step.patch), step.merge)
        else if (step.op === 'remove') history.apply(history.things.filter((one: any) => one.id !== step.id), step.merge)
        else if (step.op === 'none') history.apply(() => undefined, step.merge)
        else if (step.op === 'same') history.apply((now: any[]) => now, step.merge)
        else if (step.op === 'source') history.applySource(step.id, step.before, step.after, step.merge)
        else if (step.op === 'undo') history.undo()
        else if (step.op === 'redo') history.redo()
        view.render()
        const after = view.current()
        // a long run says only where the rock stands, to keep the answer small
        if (sequence.length > 100) {
            out.push({ rock: after.things.find((one: any) => one.id === 'rock')?.position, canUndo: after.canUndo, canRedo: after.canRedo })
            continue
        }
        out.push({
            things: after.things,
            sources: Object.entries(after.sources),
            canUndo: after.canUndo,
            canRedo: after.canRedo,
            heard: heard.flat(),
        })
    }
    return out
}
const history = inputs.histories.map(runHistory)
const changed = inputs.changed.map(([from, to]: [Record<string, string>, Record<string, string>]) =>
    changedSources({ things: [], sources: from }, { things: [], sources: to }),
)

// --- Play ---------------------------------------------------------------------------------------
function runPlay(play: any) {
    now = inputs.now
    const shownScripts = [...scripts, ...(play.scripts ?? [])]
    const shownThings = [...things, ...(play.things ?? [])]
    const logged: unknown[] = []
    const view = mount(() =>
        usePlayer({ things: shownThings, scripts: shownScripts, timeScale: play.timeScale, log: (lines: unknown[]) => logged.push(...lines) }),
    )
    const out: unknown[] = []
    for (const step of play.steps) {
        now += 17
        const player = view.current()
        logged.length = 0
        if (step.op === 'frame') player.frame(step.seconds)
        else player[step.op]()
        view.render()
        const after = view.current()
        // a long play says only where the trawler sails, to keep the answer small
        const posed =
            play.steps.length > 50 ? (after.posed?.filter((one: any) => one.id === 'trawler') ?? null) : (after.posed ?? null)
        out.push({ state: after.state, posed, time: after.time, lines: [...logged] })
    }
    return out
}
const plays = inputs.plays.map(runPlay)

// --- The assistant ----------------------------------------------------------------------------------
now = inputs.now
const probeAssistant = model.newId('probe')
const answers = inputs.prompts.map(([prompt, context, all]: [string, string | null, boolean]) => {
    const thing = context === null ? undefined : things.find((one: any) => one.id === context)
    const shown = context === 'skiff' ? things.map((one: any) => (one.id === 'skiff' ? { ...one, script: 'still.lua' } : one)) : things
    const about = context === 'skiff' ? shown.find((one: any) => one.id === 'skiff') : thing
    const reply = (all ? answerAll : answer)(prompt, about, shown, [...scripts, ...inputs.extraScripts])
    return {
        text: reply.text,
        things: reply.things ?? null,
        script: reply.script ?? null,
        select: reply.select === undefined ? 'unset' : reply.select,
    }
})

process.stdout.write(
    JSON.stringify({
        model: modelOut,
        made,
        lua: luaOut,
        locals,
        stamps,
        history,
        changed,
        step: STEP,
        plays,
        probeAssistant,
        answers,
    }),
)
