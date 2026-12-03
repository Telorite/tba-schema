// SPDX-License-Identifier: MIT
// First-party local-file runner; the currencies endpoint is never called.
import { readFileSync, writeFileSync } from "node:fs";
import { load } from "cheerio";
import { parseLastVersion } from "./src/parsers/index.ts";
import { parseNavigation } from "./src/parsers/navbar.ts";
import { parseSections } from "./src/parsers/archor.ts";
import { toCustomSchema } from "./src/to-custom-schema.ts";

const [inputPath, outputPath = "gramio-schema.json"] = process.argv.slice(2);
if (!inputPath) {
	throw new Error(
		"usage: node --experimental-strip-types gramio_local_html.mjs <html> [output.json]",
	);
}

const html = readFileSync(inputPath, "utf8");
const $ = load(html);
const version = parseLastVersion($);
const navigation = parseNavigation($);
const sections = parseSections($, navigation.slice(3)).filter(
	(item) => !item.title.includes(" "),
);
// Deliberately omit the separate currencies.json input; no network fetch is used.
const schema = toCustomSchema(version, sections);
writeFileSync(outputPath, `${JSON.stringify(schema, null, 2)}\n`);
console.log(
	JSON.stringify({
		version,
		navItems: navigation.length,
		sections: sections.length,
		methods: schema.methods.length,
		objects: schema.objects.length,
		outputPath,
	}),
);
