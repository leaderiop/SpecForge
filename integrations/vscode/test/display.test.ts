// The display door's unit test (`node:test`): compile it with the local TypeScript into a scratch directory, then run
// it with node, no install:
//   node_modules/.bin/tsc --outDir <dir> --rootDir . --module node16 --moduleResolution node16 --target es2022 \
//     --strict --types node test/display.test.ts
//   node --test <dir>/test/display.test.js
import { test } from "node:test";
import { strict as assert } from "node:assert";
import { shown } from "../src/display";

/** Whether the host's `remedy::printable` escapes `code` (its `is_unprintable`), a tab aside: `shown` keeps a tab. */
function escaped(code: number): boolean {
  return (
    (code < 0x20 && code !== 0x09) ||
    (code >= 0x7f && code <= 0x9f) ||
    [0x61c, 0x200e, 0x200f, 0x2028, 0x2029].includes(code) ||
    (code >= 0x202a && code <= 0x202e) ||
    (code >= 0x2066 && code <= 0x2069)
  );
}

test("shown escapes exactly what the host escapes but a tab, and writes it as the host does", () => {
  for (let code = 0; code <= 0xffff; code++) {
    if (code >= 0xd800 && code <= 0xdfff) {
      continue;
    }
    const c = String.fromCharCode(code);
    const expected = !escaped(code)
      ? c
      : c === "\n"
        ? "\\n"
        : c === "\r"
          ? "\\r"
          : "\\u{" + code.toString(16) + "}";
    assert.equal(shown(c), expected, "U+" + code.toString(16));
  }
  assert.equal(shown("\u{1f600}"), "\u{1f600}");
});

test("a graph node's id, title and field are shown with no raw control or bidirectional character", () => {
  const node = {
    id: "js:acme/src/a\u202eb.js::add",
    title: "t\u009b31m\u001b]0;x\u0007",
    fields: { file: "src/a\u202eb.js" },
  };
  for (const text of [node.id, node.title, node.fields.file]) {
    const out = shown(text);
    assert.ok(![...out].some((c) => escaped(c.codePointAt(0) ?? 0)), out);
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
