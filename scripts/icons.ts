// Writes the Lucide icons sokkel-ui draws with (lucide-react) as the shapes inside each one's svg,
// one line per icon, and a constant for each in Rust. An alias lucide keeps for a renamed icon is
// a line `alias<TAB>=name`, and a constant for the same icon.
//
//     bun scripts/icons.ts <sokkel-ui>
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = process.argv[2];
if (!root) throw new Error("usage: bun scripts/icons.ts <sokkel-ui>");
const lucide = join(root, "node_modules/lucide-react");
const icons = join(lucide, "dist/esm/icons");
const version = JSON.parse(readFileSync(join(lucide, "package.json"), "utf8")).version;

type Node = [string, Record<string, string>];
const lines: string[] = [];
const constants: string[] = [];
let aliases = 0;
for (const file of readdirSync(icons).filter((f) => f.endsWith(".mjs")).sort()) {
    const name = file.replace(".mjs", "");
    const source = readFileSync(join(icons, file), "utf8");
    const constant = name.toUpperCase().replaceAll("-", "_");
    const known = /^\d/.test(constant) ? `_${constant}` : constant;
    if (!/createLucideIcon\(/.test(source)) {
        const target = /from\s*['"]\.\/([\w-]+)\.mjs['"]/.exec(source)?.[1];
        if (!target) continue;
        aliases++;
        lines.push(`${name}\t=${target}`);
        constants.push(`pub const ${known}: Icon = Icon::lucide("${target}");`);
        continue;
    }
    const { __iconData } = (await import(pathToFileURL(join(icons, file)).href)) as { __iconData: { node: Node[] } };
    const shapes = __iconData.node
        .map(([tag, { key: _key, ...attrs }]) => `<${tag} ${Object.entries(attrs).map(([k, v]) => `${k}="${v}"`).join(" ")}/>`)
        .join("");
    lines.push(`${name}\t${shapes}`);
    constants.push(`pub const ${known}: Icon = Icon::lucide("${name}");`);
}
const core = join(import.meta.dir, "../crates/core");
writeFileSync(join(core, "assets/lucide.tsv"), `${lines.join("\n")}\n`);
writeFileSync(
    join(core, "src/icons.rs"),
    `//! Every Lucide icon, by name, as lucide-react ${version} draws it. Written by \`scripts/icons.ts\`; never edited.\n\nuse crate::Icon;\n\n${constants.join("\n")}\n`,
);
console.log(`${lines.length - aliases} icons and ${aliases} aliases from lucide-react ${version}`);
