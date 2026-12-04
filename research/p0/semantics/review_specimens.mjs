#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Separate re-parse of the captured Bot API HTML for the five-specimen
// fixture. Uses cheerio from the pinned GramIO checkout; it does not read the
// tba-parser/GramIO schema projections and does not reuse the fixture's values
// as parser input. Cheerio shares the parse5/htmlparser2 stack with GramIO, so
// this is not an independent parser implementation.
//
// Usage:
//   node research/p0/semantics/review_specimens.mjs \
//     --html target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body \
//     --fixture research/p0/semantics/specimens.json \
//     --cheerio target/research/p0-docs-extraction/gramio-schema-parser/node_modules/cheerio \
//     --output research/results/specimen-self-review-2026-12-03.json

import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { resolve } from "node:path";

const require = createRequire(import.meta.url);

function arg(name) {
  const index = process.argv.indexOf(`--${name}`);
  if (index < 0 || index + 1 >= process.argv.length) {
    throw new Error(`missing --${name}`);
  }
  return process.argv[index + 1];
}

const htmlPath = resolve(arg("html"));
const fixturePath = resolve(arg("fixture"));
const cheerioPath = resolve(arg("cheerio"));
const outputPath = resolve(arg("output"));

const cheerio = require(cheerioPath);
const cheerioPackage = JSON.parse(readFileSync(resolve(cheerioPath, "package.json"), "utf8"));
if (cheerioPackage.version !== "1.0.0") {
  throw new Error(`expected cheerio 1.0.0, found ${cheerioPackage.version}`);
}
const htmlBytes = readFileSync(htmlPath);
const html = htmlBytes.toString("utf8");
const fixture = JSON.parse(readFileSync(fixturePath, "utf8"));
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

if (fixture.source?.sha256 !== sha256(htmlBytes)) {
  throw new Error(
    `fixture source sha256 does not match the supplied HTML: ${fixture.source?.sha256} != ${sha256(htmlBytes)}`
  );
}
if (fixture.source?.size_bytes !== htmlBytes.length) {
  throw new Error(
    `fixture source size does not match the supplied HTML: ${fixture.source?.size_bytes} != ${htmlBytes.length}`
  );
}

const $ = cheerio.load(html);

const lines = html.split(/\r?\n/);
const normalize = (text) => String(text).replace(/\s+/g, " ").trim();

function lineOfHeading(anchor) {
  const needle = `name="${anchor}"`;
  const matches = [];
  lines.forEach((line, index) => {
    if (line.includes("<h4>") && line.includes(needle)) {
      matches.push(index + 1);
    }
  });
  if (matches.length !== 1) {
    throw new Error(`expected one h4 anchor ${anchor}, found ${matches.length}`);
  }
  return matches[0];
}

function sectionEndLine(startLine) {
  for (let index = startLine; index < lines.length; index += 1) {
    if (lines[index].includes("<h4>")) {
      return index + 1;
    }
  }
  return lines.length + 1;
}

function fieldLine(name, startLine, endLine, cursor) {
  const needle = `<td>${name}</td>`;
  for (let index = Math.max(startLine, cursor) - 1; index < endLine - 1; index += 1) {
    if (lines[index].includes(needle)) {
      return index + 1;
    }
  }
  return null;
}

function paragraphLine(startLine, endLine, needle) {
  for (let index = startLine; index < endLine - 1; index += 1) {
    if (lines[index].includes("<p>") && lines[index].includes(needle)) {
      return index + 1;
    }
  }
  return null;
}

function parseType(declared) {
  const text = normalize(declared);
  if (text === "Integer") return { kind: "integer" };
  if (text === "String") return { kind: "string" };
  if (text === "Boolean" || text === "True") return { kind: "boolean" };
  if (text === "Float") return { kind: "number" };
  if (text.startsWith("Array of ")) {
    return { kind: "array", items: parseType(text.slice("Array of ".length)) };
  }
  if (text.includes(" or ")) {
    return { kind: "one_of", variants: text.split(" or ").map(parseType) };
  }
  if (/^[A-Za-z][A-Za-z0-9_]*$/.test(text)) {
    return { kind: "reference", name: text };
  }
  throw new Error(`unrecognized declared type: ${text}`);
}

function parseReturn(description) {
  const text = normalize(description);
  let match = text.match(/Returns an Array of ([A-Za-z0-9_]+) objects?/);
  if (match) {
    return { kind: "array", items: { kind: "reference", name: match[1] } };
  }
  match = text.match(/Returns information about the bot in the form of a ([A-Za-z0-9_]+) object/);
  if (match) {
    return { kind: "reference", name: match[1] };
  }
  match = text.match(/the sent ([A-Za-z0-9_]+) is returned/);
  if (match) {
    return { kind: "reference", name: match[1] };
  }
  return null;
}

function parseFacets(declared, description) {
  const facets = { type: parseType(declared) };
  const desc = normalize(description);
  if (declared === "True") {
    facets.literal_true = true;
  }
  let match = desc.match(/Defaults? to (\d+)/i);
  if (match) {
    facets.default = Number(match[1]);
  }
  match = desc.match(/Values between (\d+)-(\d+) are accepted/i);
  if (match) {
    facets.range = { min: Number(match[1]), max: Number(match[2]) };
  }
  match = desc.match(/(\d+)-(\d+) characters/i);
  if (match) {
    facets.length = { min: Number(match[1]), max: Number(match[2]) };
  }
  if (/required unless|required if/i.test(desc)) {
    facets.condition = { state: "unsupported", basis: "description_prose" };
  }
  if (/Should be positive/i.test(desc)) {
    facets.prose_constraint = { state: "unsupported", basis: "description_prose" };
  }
  return facets;
}

function parseRequired(description, requiredCell) {
  if (requiredCell !== undefined) {
    return requiredCell === "Yes";
  }
  return !/^Optional\b/.test(description);
}

function compareFacets(expected, actual) {
  const mismatches = [];
  for (const key of ["type", "default", "range", "length", "literal_true", "condition", "prose_constraint"]) {
    const hasExpected = Object.prototype.hasOwnProperty.call(expected, key);
    const hasActual = Object.prototype.hasOwnProperty.call(actual, key);
    if (hasExpected !== hasActual) {
      mismatches.push({ facet: key, expected: expected[key], actual: actual[key], reason: "presence" });
      continue;
    }
    if (!hasExpected) continue;
    if (key === "condition" || key === "prose_constraint") {
      if (expected[key].state !== "unsupported" || actual[key].state !== "unsupported") {
        mismatches.push({ facet: key, expected: expected[key], actual: actual[key], reason: "state" });
      }
      continue;
    }
    if (JSON.stringify(expected[key]) !== JSON.stringify(actual[key])) {
      mismatches.push({ facet: key, expected: expected[key], actual: actual[key], reason: "value" });
    }
  }
  return mismatches;
}

const mismatches = [];
const notes = [];
let checkedFields = 0;
let checkedReturns = 0;
let sourceLineMatches = 0;
let typeMatches = 0;
let requiredMatches = 0;
let requiredBasisMatches = 0;
let facetMatches = 0;
let descriptionLineMatches = 0;
let returnLineMatches = 0;
let parameterLineMatches = 0;

for (const specimen of fixture.specimens) {
  const anchor = specimen.anchor.replace(/^#/, "");
  const headingLine = lineOfHeading(anchor);
  if (headingLine !== specimen.source_line) {
    mismatches.push({
      path: `${specimen.name}.heading`,
      expected: specimen.source_line,
      actual: headingLine,
      reason: "source_line",
    });
  }
  const endLine = sectionEndLine(headingLine);
  const heading = $(`h4 a[name="${anchor}"]`).first().closest("h4");
  if (heading.length !== 1) {
    throw new Error(`heading not found for ${specimen.name}`);
  }
  const section = heading.nextUntil("h4");
  const description = normalize(section.filter("p").first().text());
  const descriptionLine = paragraphLine(headingLine, endLine, "");
  if (descriptionLine !== specimen.description_line) {
    mismatches.push({
      path: `${specimen.name}.description_line`,
      expected: specimen.description_line,
      actual: descriptionLine,
      reason: "source_line",
    });
  } else {
    descriptionLineMatches += 1;
  }
  const table = section.filter("table").first();
  const headers = table.find("thead th").toArray().map((cell) => normalize($(cell).text()));
  const rows = table.find("tbody tr").toArray().map((row) =>
    $(row).find("td").toArray().map((cell) => normalize($(cell).text()))
  );

  if (specimen.kind === "method") {
    const explicitNoParameters = specimen.parameters?.explicit_absence === true;
    if (!(table.length === 0 && explicitNoParameters)) {
      const expectedHeaders = ["Parameter", "Type", "Required", "Description"];
      if (JSON.stringify(headers) !== JSON.stringify(expectedHeaders)) {
        mismatches.push({
          path: `${specimen.name}.headers`,
          expected: expectedHeaders,
          actual: headers,
          reason: "table_header",
        });
      }
    }
  } else {
    const expectedHeaders = ["Field", "Type", "Description"];
    if (JSON.stringify(headers) !== JSON.stringify(expectedHeaders)) {
      mismatches.push({
        path: `${specimen.name}.headers`,
        expected: expectedHeaders,
        actual: headers,
        reason: "table_header",
      });
    }
  }

  const parsedFields = rows.map((cells) => {
    if (specimen.kind === "method") {
      const [name, declared, requiredCell, descriptionText] = cells;
      return { name, declared, requiredCell, description: descriptionText };
    }
    const [name, declared, descriptionText] = cells;
    return { name, declared, description: descriptionText };
  });

  if (parsedFields.length !== specimen.fields.length) {
    mismatches.push({
      path: `${specimen.name}.field_count`,
      expected: specimen.fields.length,
      actual: parsedFields.length,
      reason: "field_count",
    });
  }

  let cursor = headingLine;
  for (let index = 0; index < Math.max(parsedFields.length, specimen.fields.length); index += 1) {
    const parsed = parsedFields[index];
    const expected = specimen.fields[index];
    if (!parsed || !expected) {
      mismatches.push({
        path: `${specimen.name}.field[${index}]`,
        expected: expected?.name ?? null,
        actual: parsed?.name ?? null,
        reason: "field_order",
      });
      continue;
    }
    checkedFields += 1;
    if (parsed.name !== expected.name) {
      mismatches.push({
        path: `${specimen.name}.field[${index}].name`,
        expected: expected.name,
        actual: parsed.name,
        reason: "field_name",
      });
      continue;
    }
    const actualLine = fieldLine(parsed.name, headingLine, endLine, cursor);
    if (actualLine !== expected.source_line) {
      mismatches.push({
        path: `${specimen.name}.${parsed.name}.source_line`,
        expected: expected.source_line,
        actual: actualLine,
        reason: "source_line",
      });
    } else {
      sourceLineMatches += 1;
    }
    if (actualLine !== null) cursor = actualLine;

    if (parsed.declared !== expected.declared_type) {
      mismatches.push({
        path: `${specimen.name}.${parsed.name}.declared_type`,
        expected: expected.declared_type,
        actual: parsed.declared,
        reason: "declared_type",
      });
    } else {
      typeMatches += 1;
    }

    const parsedRequired = parseRequired(parsed.description, parsed.requiredCell);
    if (parsedRequired === expected.required) {
      requiredMatches += 1;
    } else {
      mismatches.push({
        path: `${specimen.name}.${parsed.name}.required`,
        expected: expected.required,
        actual: parsedRequired,
        reason: "requiredness",
      });
    }
    const parsedRequiredBasis = specimen.kind === "method"
      ? "required_column"
      : (parsedRequired ? "absence_of_optional_prefix" : "optional_prefix");
    if (parsedRequiredBasis === expected.required_basis) {
      requiredBasisMatches += 1;
    } else {
      mismatches.push({
        path: `${specimen.name}.${parsed.name}.required_basis`,
        expected: expected.required_basis,
        actual: parsedRequiredBasis,
        reason: "required_basis",
      });
    }
    const parsedFacets = parseFacets(parsed.declared, parsed.description);

    const facetDiffs = compareFacets(expected.facets, parsedFacets);
    if (facetDiffs.length === 0) {
      facetMatches += 1;
    } else {
      for (const diff of facetDiffs) {
        mismatches.push({
          path: `${specimen.name}.${parsed.name}.${diff.facet}`,
          expected: diff.expected,
          actual: diff.actual,
          reason: diff.reason,
        });
      }
    }
  }

  if (specimen.kind === "method") {
    const hasNoParameters = /Requires no parameters/i.test(description);
    if (specimen.parameters?.explicit_absence) {
      const actualParameterLine = paragraphLine(headingLine, endLine, "Requires no parameters");
      if (!hasNoParameters || parsedFields.length !== 0 || actualParameterLine !== specimen.parameters.source_line) {
        mismatches.push({
          path: `${specimen.name}.parameters`,
          expected: {
            explicit_absence: true,
            count: 0,
            source_line: specimen.parameters.source_line,
          },
          actual: {
            explicit_text: hasNoParameters,
            count: parsedFields.length,
            source_line: actualParameterLine,
          },
          reason: "explicit_absence",
        });
      } else {
        parameterLineMatches += 1;
      }
    }
    if (specimen.return) {
      const returnLine = paragraphLine(headingLine, endLine, "Returns") ??
        paragraphLine(headingLine, endLine, "is returned");
      if (!description.includes("Returns") && !description.includes("is returned")) {
        mismatches.push({
          path: `${specimen.name}.return`,
          expected: specimen.return.type,
          actual: null,
          reason: "return_sentence",
        });
      } else {
        const parsedReturn = parseReturn(description);
        if (JSON.stringify(parsedReturn) !== JSON.stringify(specimen.return.type)) {
          mismatches.push({
            path: `${specimen.name}.return`,
            expected: specimen.return.type,
            actual: parsedReturn,
            reason: "return_type",
          });
        } else if (returnLine !== specimen.return.source_line) {
          mismatches.push({
            path: `${specimen.name}.return.source_line`,
            expected: specimen.return.source_line,
            actual: returnLine,
            reason: "source_line",
          });
        } else {
          returnLineMatches += 1;
          checkedReturns += 1;
        }
      }
    }
  }
}

const summary = {
  specimens: fixture.specimens.length,
  fields: checkedFields,
  returns: checkedReturns,
  heading_anchors: fixture.specimens.length,
  description_lines: descriptionLineMatches,
  source_lines: sourceLineMatches,
  declared_types: typeMatches,
  requiredness: requiredMatches,
  required_basis: requiredBasisMatches,
  facet_sets: facetMatches,
  return_lines: returnLineMatches,
  parameter_lines: parameterLineMatches,
  mismatches: mismatches.length,
};

const report = {
  format: "tba-docs-specimen-self-review-v0",
  status: "separate re-parse by the same agent; shares the GramIO parser lineage; not a second-person review; no contract accepted",
  inputs: {
    html: { path: "target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body", sha256: sha256(htmlBytes) },
    fixture: { path: "research/p0/semantics/specimens.json", sha256: sha256(readFileSync(fixturePath)) },
    parser: `cheerio ${cheerioPackage.version} (htmlparser2/parse5) from the pinned GramIO checkout`,
    node: process.version,
  },
  summary,
  mismatches,
  notes: [
    "The review reparses the same captured HTML with cheerio and compares table cells, row order, source lines and derived facets to the fixture.",
    "The supplied HTML must match the fixture's declared capture sha256 and byte length.",
    "It does not use tba-parser or GramIO schema projections as expected values.",
    "cheerio uses the parse5/htmlparser2 stack also used by the GramIO harness; this is a separate re-parse, not an independent parser implementation, and shared-parser risk remains.",
    "For objects without a Required column, required_basis records derivation from the description's Optional prefix; it is not an independent docs fact.",
    "condition and prose_constraint facets are checked for presence and unsupported state only; their prose-derived value/basis labels remain manual interpretations and are not re-derived here.",
    "It is a self-review by the fixture author, not an independent second-person review.",
    "multipart classification is derived from the absence of file-upload parameters, not from a docs table cell; it is not counted as a docs-fact match.",
    "The review depends on the ignored pinned HTML and the ignored GramIO checkout's cheerio installation; a clean checkout cannot replay it.",
  ],
};

writeFileSync(outputPath, `${JSON.stringify(report, null, 2)}\n`);
console.log(JSON.stringify({ output: outputPath, sha256: sha256(readFileSync(outputPath)), summary }, null, 2));
if (mismatches.length > 0) {
  process.exitCode = 1;
}
