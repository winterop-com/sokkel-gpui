/** What the web's DHIS2 modules give: see `../web.ts`. What is asked is in `inputs.json`. */
const [SRC, INPUTS] = process.argv.slice(2)
const inputs = JSON.parse(await Bun.file(INPUTS!).text())
const HELD = Date.UTC(2026, 10, 5, 9, 0, 0)
Date.now = () => HELD
const { configureDemo } = await import(`${SRC}/../node_modules/tidevann-shared/backend/store.ts`)
configureDemo({ app: 'dhis2' })
const x = await import(`${SRC}/data/expression.ts`)
const c = await import(`${SRC}/data/check.ts`)
const m = await import(`${SRC}/data/metadata.ts`)
const p = await import(`${SRC}/data/program.ts`)
const b = await import(`${SRC}/data/backend.ts`)
const v = await import(`${SRC}/data/values.ts`)
const s = await import(`${SRC}/data/versions.ts`)

const indicators = await b.indicators.list()
const rules = await b.validationRules.list()
const programRules = await b.programRules.list()

const { expressions, rules: ruleTexts, odd, places: PLACES } = inputs
const forms = inputs.forms.map((one: any) => Object.fromEntries(one))

const read = (source: string) => {
    try {
        return { tree: x.parse(source) }
    } catch (error: any) {
        return { message: error.message, from: error.span.from, to: error.span.to }
    }
}
const context = (language: string, version: string) =>
    language === 'rule'
        ? { version, variables: p.VARIABLES, evaluatedVariables: p.EVALUATED_VARIABLES }
        : { version, indicators: indicators.map((one: any) => one.id) }
const findings = (language: string) => (source: string) => s.VERSIONS.map((version: string) => c.check(source, language, context(language, version)).findings)
// what an expression without an error gives, or none for one the server refuses
const worked = (source: string) => {
    const checked = c.check(source, 'expression', context('expression', s.LATEST))
    if (checked.findings.some((one: any) => one.tone === 'error')) return null
    return PLACES.map(([unit, period]: [string, string]) => b.aggregate(checked.node, unit, period))
}
const onForm = (source: string) => {
    const checked = c.check(source, 'rule', context('rule', s.LATEST))
    if (checked.findings.some((one: any) => one.tone === 'error')) return null
    const values = forms[1]
    return x.evaluate(checked.node, {
        item: (node: any) => {
            const body = node.body.trim()
            if (node.kind === '#' || node.kind === 'A') return values[body] ?? null
            if (node.kind === 'C') return m.constant(body)?.value ?? null
            if (node.kind === 'V') return body === 'event_date' ? '2026-11-02' : body === 'current_date' ? m.TODAY : null
            return null
        },
    })
}
const ran = (list: any[], form: any, version: string) => {
    const run = p.runRules(list, form, '2026-11-02', version)
    return { hidden: [...run.hidden], assigned: Object.entries(run.assigned), effects: run.effects, broken: run.broken }
}
const sites = m.sitesUnder(m.ROOT).map((one: any) => one.id)
const violations = (rule: any) => {
    const left = c.check(rule.left, 'expression', context('expression', s.LATEST)).node
    const right = c.check(rule.right, 'expression', context('expression', s.LATEST)).node
    const strategies = Object.keys(b.STRATEGIES)
    return Object.keys(b.OPERATORS).flatMap((operator) =>
        strategies.map((strategy) => {
            const run = b.runRule({ ...rule, operator, leftStrategy: strategy, rightStrategy: strategies[2] }, left, right, sites, m.PERIODS)
            return [run.tried, run.skipped, run.violations.length, run.violations.slice(0, 3).map((one: any) => [one.unit, one.period, one.left, one.right])]
        }),
    )
}
const asIs = (rule: any) => {
    const left = c.check(rule.left, 'expression', context('expression', s.LATEST)).node
    const right = c.check(rule.right, 'expression', context('expression', s.LATEST)).node
    const run = b.runRule(rule, left, right, sites, m.PERIODS)
    return { ...run, violations: run.violations.map((one: any) => [one.unit, one.period, one.left, one.right]) }
}
const valuesOf = (unit: any) =>
    m.DATA_ELEMENTS.flatMap((element: any) => [null, ...element.categoryCombo.combos.map((one: any) => one.id)].map((combo) => m.PERIODS.map((period: string) => v.dataValue(element.id, combo, unit.id, period))))

const data = {
    uids: inputs.words.map((one: string) => [m.uid(one), m.hashed(one)]),
    versions: s.VERSIONS.map((version: string) => s.namesOf(version)),
    units: m.ORG_UNITS,
    paths: m.ORG_UNITS.map((one: any) => [m.pathOf(one.id).map((o: any) => o.code), m.childrenOf(one.id).map((o: any) => o.code), m.sitesUnder(one.id).length]),
    elements: m.DATA_ELEMENTS,
    combos: m.CATEGORY_COMBOS,
    set: m.DATA_SET,
    constants: m.CONSTANTS,
    periods: m.PERIODS.map((one: string) => [one, m.periodLabel(one), m.daysIn(one), inputs.shifts.map((by: number) => m.shiftPeriod(one, by))]),
    program: { ...p.PROGRAM, fields: p.FIELDS, evaluated: p.EVALUATED_VARIABLES },
    actions: Object.entries(p.ACTIONS),
    indicators, validationRules: rules, programRules,
    types: Object.entries(b.INDICATOR_TYPES), operators: Object.entries(b.OPERATORS), strategies: Object.entries(b.STRATEGIES),
    server: b.SERVER,
    evaluated: Object.entries(x.EVALUATED).map(([name, [least, most]]: any) => [name, least, most === Infinity ? null : most]),
    values: m.ORG_UNITS.map(valuesOf),
    reports: m.ORG_UNITS.map((one: any) => m.PERIODS.map((period: string) => { const r = v.reports(one.id, period); return [r.actual, r.expected] })),
    read: expressions.map(read),
    readRules: ruleTexts.map(read),
    found: expressions.map(findings('expression')),
    foundRules: ruleTexts.map(findings('rule')),
    described: expressions.map((one: string) => x.describe(one, c.itemName)),
    worked: expressions.map(worked),
    onForm: ruleTexts.map(onForm),
    indicatorValues: indicators.map((one: any) => {
        const top = c.check(one.numerator, 'expression', context('expression', s.LATEST)).node, bottom = c.check(one.denominator, 'expression', context('expression', s.LATEST)).node
        return top && bottom ? m.ORG_UNITS.map((unit: any) => b.indicatorValue(top, bottom, one.type, unit.id, m.PERIODS[11])) : null
    }),
    violations: rules.map(violations),
    asWritten: rules.map(asIs),
    runs: s.VERSIONS.map((version: string) => forms.map((form: any) => ran(programRules, form, version))),
    oddRuns: forms.map((form: any) => ran(odd, form, s.LATEST)),
}
process.stdout.write(JSON.stringify(data))
