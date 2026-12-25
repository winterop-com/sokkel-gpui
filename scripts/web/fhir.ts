/** What the web's FHIR modules give, the clock held: see `../web.ts`. */
const [SRC, INPUTS] = process.argv.slice(2)
const inputs = JSON.parse(await Bun.file(INPUTS!).text())
let now: number = inputs.now
Date.now = () => now
performance.now = () => 0
console.log = () => {}
console.warn = () => {}
const RealDate = Date
globalThis.Date = class extends RealDate {
    constructor(...args: any[]) { if (args.length === 0) super(now); else super(...(args as [])) }
    static now() { return now }
} as DateConstructor
const kept = new Map<string, string>()
const element = () => ({ style: { setProperty() {}, removeProperty() {} }, dataset: {}, classList: { add() {}, remove() {}, toggle() {}, contains: () => false }, setAttribute() {}, removeAttribute() {}, getAttribute: () => null, appendChild() {}, remove() {}, click() {} })
Object.assign(globalThis, {
    window: { location: { href: 'https://example.org/#/', hash: '#/', origin: 'https://example.org', pathname: '/' }, innerWidth: 1440, setTimeout: (fn: any) => { queueMicrotask(fn); return 0 }, clearTimeout() {}, addEventListener() {}, removeEventListener() {}, matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) },
    document: { head: null, body: { style: {}, appendChild() {}, append() {} }, documentElement: element(), createElement: element, querySelector: () => null, addEventListener() {}, removeEventListener() {}, visibilityState: 'visible' },
    localStorage: { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k), key: (i: number) => [...kept.keys()][i] ?? null, get length() { return kept.size } },
})
globalThis.setTimeout = ((fn: any) => { queueMicrotask(fn); return 0 }) as any
const { configureDemo } = await import(`${SRC}/../node_modules/tidevann-shared/backend/index.ts`)
configureDemo({ app: 'fhir' })
const modelModule = await import(`${SRC}/data/model.ts`)
const typesModule = await import(`${SRC}/data/types.ts`)
const seedModule = await import(`${SRC}/data/seed.ts`)
const validateModule = await import(`${SRC}/data/validate.ts`)
const evaluateModule = await import(`${SRC}/data/evaluate.ts`)
const server = await import(`${SRC}/data/server.ts`)
const searchModule = await import(`${SRC}/data/search.ts`)
const { diffLines, foldDiff } = await import(`${SRC}/../../../../packages/core/src/components/DiffView.shared.ts`)

/** A long answer by its length and a hash (FNV-1a over its UTF-8), so the file stays small. */
const short = (value: unknown, most = 1200): unknown => {
    const text = JSON.stringify(value) ?? 'null'
    if (text.length <= most) return JSON.parse(text)
    let hash = 0x811c9dc5
    for (const byte of new TextEncoder().encode(text)) hash = Math.imul(hash ^ byte, 0x01000193) >>> 0
    return { length: text.length, hash }
}
const seeded: any[] = seedModule.seed()
const seedResources = seeded.map((one: any) => one.resource)
const keyOf = (resource: any) => `${resource.resourceType}/${resource.id}`
const seedKeys = new Set(seedResources.map(keyOf))
const byKey = (key: string) => seedResources.find((one: any) => keyOf(one) === key)
function resourceOf(input: any): unknown {
    if (input.raw !== undefined) return input.raw
    const base = input.base === undefined ? {} : structuredClone(byKey(input.base))
    for (const [name, value] of Object.entries(input.set ?? {})) base[name] = value
    for (const name of input.drop ?? []) delete base[name]
    return base
}
const model = {
    issuePaths: inputs.issuePaths.map(([type, path]: any) => modelModule.issuePath(type, path ?? undefined)),
    outcome: modelModule.outcome('Patient', inputs.outcomeIssues),
    refused: inputs.refusals.map(([status, issues]: any) => new modelModule.Refused(status, issues).message),
    concepts: inputs.concepts.map(modelModule.conceptText),
    names: inputs.names.map(modelModule.humanName),
    quantities: inputs.quantities.map(modelModule.quantityText),
    references: inputs.references.map(modelModule.referenceText),
    base64: inputs.texts.map((text: string) => { const data = modelModule.toBase64(text); return [data, modelModule.fromBase64(data)] }),
}
const names = [...typesModule.TYPE_NAMES, 'Nothing']
const types = {
    names: typesModule.TYPE_NAMES,
    types: typesModule.TYPES.map((one: any) => short([one.name, one.about, one.elements.map((element: any) => Object.fromEntries(Object.entries(element).sort(([a], [b]) => (a < b ? -1 : 1))))])),
    schemas: names.map((name: string) => short(typesModule.schemaFor(name) ?? null)),
    patterns: inputs.patterns.map(([type, value]: any) => typesModule.patternOf(type)?.test(value) ?? null),
}
const exists = (key: string) => seedKeys.has(key)
const validate = {
    given: inputs.validations.map((input: any) => validateModule.validate(resourceOf(input), input.type, input.id ?? undefined, exists)),
    seed: seedResources.flatMap((resource: any) => validateModule.validate(resource, resource.resourceType, resource.id, exists)),
    headers: inputs.cql.map((text: string) => validateModule.cqlHeader(text) ?? null),
}
const bundle = { resourceType: 'Bundle', id: 'server', type: 'collection', total: seedResources.length, entry: seedResources.map((resource: any) => ({ resource })) }
const subjectOf = (name: string) => (name === 'bundle' ? bundle : byKey(name))
const fhirpath = {
    evaluations: inputs.fhirpath.map(([subject, expression]: any) => {
        const { ms, ...rest } = evaluateModule.evaluate(expression, subjectOf(subject))
        return short(rest, 600)
    }),
    none: evaluateModule.evaluate('id', undefined),
    functions: evaluateModule.FUNCTIONS,
    variables: evaluateModule.VARIABLES,
    elementNames: inputs.elementNames.map((name: string) => evaluateModule.elementNames(name === 'bundle' ? seedResources.slice(0, 80) : subjectOf(name)).map((one: any) => one.label)),
    words: inputs.words.map((word: string) => evaluateModule.describeWord(word)),
}
const stored = seedResources.map((resource: any) => ({ id: keyOf(resource), type: resource.resourceType, resource }))
const search = {
    params: names.map((name: string) => searchModule.paramsOf(name)),
    resultParams: searchModule.RESULT_PARAMS,
    queries: inputs.queries.map((text: string) => searchModule.readQuery(text)),
    results: inputs.searches.map(([text, size]: any) => {
        const result = searchModule.search(stored, text, size)
        return { ...result, matches: result.matches.map((row: any) => row.id), bundle: short(result.bundle, 400) }
    }),
}
const parsed = inputs.json.map((text: string) => {
    try { return { ok: server.parse(text) } } catch (error: any) { return { refused: { status: error.status, issues: error.issues } } }
})
const diffs = inputs.diffs.map(([before, after, context]: any) => { const lines = diffLines(before, after); return { lines, rows: foldDiff(lines, context) } })
const seed = {
    vitals: seedModule.VITALS,
    templates: names.map((name: string) => short(seedModule.template(name))),
    seeded: seeded.map((one: any) => [keyOf(one.resource), short(one, 0)]),
    resources: short(await server.resources.list(), 0),
    history: short(await server.history.list(), 0),
    pointing: inputs.pointing.map((key: string) => server.pointingAt(stored, key)),
}
const steps: unknown[] = []
for (const step of inputs.serverSteps) {
    now += 60000
    try {
        const answer = step.op === 'update' ? await server.update(step.type, step.id, resourceOf(step.resource), step.readAt)
            : step.op === 'create' ? await server.create(step.type, resourceOf(step.resource))
            : await server.remove(step.key)
        steps.push({ kept: answer === undefined ? null : JSON.parse(JSON.stringify(answer)) })
    } catch (error: any) {
        steps.push({ status: error.status ?? 0, issues: error.issues ?? String(error), message: error.message })
    }
}
const after = {
    resources: short(await server.resources.list(), 0),
    history: (await server.history.list()).slice(0, 8).map((one: any) => ({ ...one, resource: short(one.resource) })),
}
process.stdout.write(JSON.stringify({ server: server.SERVER, me: server.ME, model, types, validate, fhirpath, search, parsed, diffs, seed, steps, after }))
