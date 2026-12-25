/** What the web's dataviz modules give: see `../web.ts`. */
const [SRC, INPUTS] = process.argv.slice(2)
const inputs = JSON.parse(await Bun.file(INPUTS!).text())
const model = await import(`${SRC}/model.ts`)
const seed = await import(`${SRC}/seed.ts`)
const parse = await import(`${SRC}/parse.ts`)
const shape = await import(`${SRC}/shape.ts`)
const share = await import(`${SRC}/share.ts`)
const views = await import(`${SRC}/views.ts`)
const { CARRIED } = await import(`${SRC}/themes.ts`)

function hash(text: string): number {
    let hash = 0x811c9dc5
    for (const byte of new TextEncoder().encode(text)) hash = Math.imul(hash ^ byte, 0x01000193) >>> 0
    return hash
}
/** Rows of cells in brief: how many, a few, and a digest of them all. */
const lines = (rows: any[][]) => ({
    count: rows.length,
    head: rows.slice(0, 2),
    last: rows.at(-1) ?? null,
    digest: hash(rows.map((row) => row.map((cell) => (cell === null || cell === undefined ? '' : String(cell))).join('\t')).join('\n')),
})
function imported(id: string, text: string) {
    const result = parse.parseTable(text)
    const table = result.ok ? result.table : { names: text.split(/[;,]/).map((one: string) => one.trim()), rows: [] }
    const columns = parse.columnsOf(table)
    return { id, name: id, description: '', source: 'paste', columns, rows: parse.rowsOf(table, columns, id), updatedAt: '' }
}
const datasets = [...seed.seedDatasets(), ...Object.entries(inputs.extra).map(([id, text]) => imported(id, text as string))]
const byId = (id: string) => datasets.find((one: any) => one.id === id)
const BASE = { view: 'bar', aggregate: 'sum', bin: 'month', sort: 'natural', limit: 0, stack: false, horizontal: false, palette: 'default' }
const cells = (dataset: any, rows: any[]) => rows.map((row) => [row.id, ...dataset.columns.map((column: any) => row[column.id] ?? null)])
function brief(shaped: any) {
    const { rows, regions, order, table, ...rest } = shaped
    return {
        ...rest,
        order: order === undefined ? null : lines(order.map((one: string) => [one])),
        names: table.names,
        table: lines(table.rows),
        regions: lines([...regions.entries()]),
        fields: Object.keys(rows[0] ?? {}),
        rows: lines(rows.map((row: any) => Object.values(row))),
    }
}
const set = ({ rows, ...rest }: any) => ({ ...rest, rows: lines(cells({ columns: rest.columns }, rows)) })
const prefsOf = ([numbers, decimals]: [string, string]) => ({ ...model.DEFAULT_PREFERENCES, numbers, decimals })
async function unpacked(text: string) {
    try {
        const { name, spec, dataset } = await share.unpackChart(text)
        return { name, spec, dataset: { ...dataset, rows: lines(dataset.rows) } }
    } catch (error) {
        return { error: (error as Error).message }
    }
}
const out = {
    model: {
        columnTypes: model.COLUMN_TYPES, aggregates: model.AGGREGATES, bins: model.BINS, sorts: model.SORTS, limits: model.LIMITS,
        palettes: model.PALETTES, themeTokens: model.THEME_TOKENS, defaultPrefs: model.DEFAULT_PREFERENCES, views: views.VIEWS, themes: CARRIED,
        paletteOf: inputs.paletteOf.map(([id, chosen]: [string, string]) => model.paletteOf(id, { ...model.DEFAULT_PREFERENCES, palette: chosen }) ?? null),
        orderBoards: inputs.boardOrders.map((order: string[] | null) => model.orderBoards(seed.seedBoards(), order ?? undefined).map((board: any) => board.id)),
        counted: inputs.counted.map(([count, noun, plural]: [number, string, string | null]) => model.counted(count, noun, plural ?? undefined)),
    },
    seed: { datasets: seed.seedDatasets().map(set), charts: seed.seedCharts(), boards: seed.seedBoards(), regions: seed.REGION_NAMES },
    parse: {
        tables: inputs.parse.map((text: string) => {
            const result = parse.parseTable(text)
            if (!result.ok) return { error: result.error }
            const columns = parse.columnsOf(result.table)
            return { format: result.format, table: result.table, columns, rows: cells({ columns }, parse.rowsOf(result.table, columns, 'p')) }
        }),
        delimited: inputs.parse.map((text: string) => parse.readDelimited(text)),
        names: inputs.names.map(parse.uniqueNames),
        numbers: inputs.numbers.map(parse.numberOf),
        days: inputs.days.map(parse.dayOf),
        regions: inputs.days.concat(['Bomi', ' grand kru ', 'Nowhere']).map(parse.isRegion),
        normalized: inputs.numbers.concat(inputs.days).flatMap((text: string) => ['text', 'number', 'date', 'region'].map((type) => parse.normalize(text, type))),
        csv: inputs.csv.map(([names, rows]: [string[], unknown[][]]) => parse.toCsv(names, rows)),
        files: inputs.files.map(parse.fileName),
    },
    shape: {
        typed: datasets.map((one: any) => cells(one, shape.typedRows(one).slice(0, 12)).map((row) => row.slice(1))),
        binKeys: inputs.binKeys.map(([day, bin]: [string, string]) => shape.binKey(day, bin)),
        binLabels: inputs.binLabels.map(([key, bin, withYear]: [string, string, boolean]) => shape.binLabel(key, bin, withYear)),
        formats: inputs.prefs.map((pair: [string, string]) => inputs.formats.map(shape.formatter(prefsOf(pair)))),
        breaks: inputs.breaks.map(shape.breaksOf),
        collated: inputs.collate.map((names: string[]) =>
            shape.filterFields({ ...imported('c', 'Name\nx'), rows: names.map((name, at) => ({ id: `r${at}`, c1: name })) })[0].options.map((one: any) => one.value)),
        combos: inputs.combos.map(([id, spec]: [string, any]) => {
            const dataset = byId(id)
            const full = { ...BASE, ...spec }
            return { measure: shape.measureName(dataset, full), shaped: brief(shape.shape(dataset, full)), suggest: shape.suggest(dataset, full).map(({ id, ...one }: any) => one) }
        }),
        filtered: seed.seedCharts().flatMap((chart: any) =>
            inputs.filters.map((filters: any[]) => {
                const dataset = byId(chart.datasetId)
                const own = shape.filtersFor(dataset, filters)
                return { own, shaped: brief(shape.shape(dataset, chart.spec, own)) }
            }),
        ),
        fields: datasets.map((one: any) => shape.filterFields(one).map((field: any) => ({ id: field.id, label: field.label, type: field.type, options: (field.options ?? []).map((option: any) => option.value) }))),
        starting: datasets.flatMap((one: any) => ['sum', 'avg'].map((aggregate) => shape.startingSpec(one, { ...model.DEFAULT_PREFERENCES, aggregate }))),
    },
    sharing: {
        packed: await Promise.all(seed.seedCharts().map(async (chart: any) => {
            const packed = await share.packChart(chart.name, chart.spec, byId(chart.datasetId))
            return { packed: chart.id === 'ch-cities' || chart.id === 'ch-rain-map' ? packed : null, back: await unpacked(packed) }
        })),
        unpacked: await Promise.all(inputs.shares.map(unpacked)),
    },
}
process.stdout.write(JSON.stringify(out, null, 1) + '\n')
