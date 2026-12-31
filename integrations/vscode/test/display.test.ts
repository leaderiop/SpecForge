// The display door's unit test (`node:test`): compile it with the local TypeScript into a scratch directory, then run
// it with node, no install:
//   node_modules/.bin/tsc --outDir <dir> --rootDir . --module node16 --moduleResolution node16 --target es2022 \
//     --strict --types node --resolveJsonModule --esModuleInterop test/display.test.ts test/graph-script.test.ts
//   node --test <dir>/test/display.test.js <dir>/test/graph-script.test.js
import { test } from "node:test";
import { strict as assert } from "node:assert";
import { shown } from "../src/display";
import table from "./fixtures/display-table.json";

/** What `shown` writes for `code`: the host's display from the table (the lsp crate's `client_display.rs` proves the
 * host writes it), a tab kept, and every other character as it is. */
const escaped = new Map<number, string>(table.escaped.map(([code, display]) => [Number(code), String(display)]));
function expected(code: number): string {
  return code === table.tab.code ? table.tab.client : escaped.get(code) ?? String.fromCodePoint(code);
}

test("shown writes what the host's printable writes for every character, a tab kept", () => {
  for (let code = 0; code <= 0xffff; code++) {
    if (code >= 0xd800 && code <= 0xdfff) {
      continue;
    }
    assert.equal(shown(String.fromCharCode(code)), expected(code), "U+" + code.toString(16));
  }
  for (const code of table.kept) {
    assert.equal(shown(String.fromCodePoint(code)), String.fromCodePoint(code), "U+" + code.toString(16));
  }
  assert.equal(table.tab.host, "\\t");
  assert.equal(shown("\t"), "\t");
});

test("a graph node's id, title and field are shown with no raw control or bidirectional character", () => {
  const node = {
    id: "js:acme/src/a\u202eb.js::add",
    title: "t\u009b31m\u001b]0;x\u0007",
    fields: { file: "src/a\u202eb.js" },
  };
  for (const text of [node.id, node.title, node.fields.file]) {
    const out = shown(text);
    assert.ok(![...out].some((c) => escaped.has(c.codePointAt(0) ?? 0)), out);
  }
  assert.equal(shown(node.id), "js:acme/src/a\\u{202e}b.js::add");
  assert.equal(shown(node.title), "t\\u{9b}31m\\u{1b}]0;x\\u{7}");
  assert.equal(shown("a\tb"), "a\tb");
  assert.equal(shown(3), "3");
});

test("the graph webview runs the same function from its source", () => {
  const again = new Function("return " + shown.toString() + ";")() as (text: unknown) => string;
  assert.equal(again("a\u202eb\n"), "a\\u{202e}b\\n");
});
