// The graph webview's script on a stub page (`node:test`; compiled and run as test/display.test.ts says): it runs from
// its source as the panel writes it into the page, loads a graph, and shows the hover of a kind's group and of an
// entity, each through the door.
import { test } from "node:test";
import { strict as assert } from "node:assert";
import { graphScript } from "../src/graph-script";
import { shown } from "../src/display";

type Listener = (event: unknown) => void;

/** An element of the stub page: what the script sets, appends and listens to. */
class Stub {
  children: Stub[] = [];
  attributes = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  classes = new Set<string>();
  textContent = "";
  className = "";
  dataset: Record<string, string> = {};
  style: Record<string, unknown> = { setProperty() {} };
  classList = {
    add: (name: string) => this.classes.add(name),
    remove: (name: string) => this.classes.delete(name),
    contains: (name: string) => this.classes.has(name),
  };
  constructor(readonly tag: string) {}
  set innerHTML(_html: string) {
    this.children = [];
  }
  appendChild(child: Stub) {
    this.children.push(child);
    return child;
  }
  setAttribute(name: string, value: string) {
    this.attributes.set(name, value);
  }
  addEventListener(type: string, listener: Listener) {
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), listener]);
  }
  fire(type: string, event: unknown) {
    for (const listener of this.listeners.get(type) ?? []) {
      listener(event);
    }
  }
  remove() {}
  getBoundingClientRect() {
    return { width: 800, height: 600, left: 0, top: 0 };
  }
}

/** The page the panel's template writes, its elements by id, and the window's message listeners. */
function page() {
  const elements = new Map<string, Stub>();
  const window = new Stub("window");
  const document = Object.assign(new Stub("document"), {
    body: new Stub("body"),
    getElementById(id: string) {
      const found = elements.get(id) ?? new Stub("#" + id);
      elements.set(id, found);
      return found;
    },
    createElement: (tag: string) => new Stub(tag),
    createElementNS: (_ns: string, tag: string) => new Stub(tag),
  });
  const globals = globalThis as unknown as Record<string, unknown>;
  globals.document = document;
  globals.window = window;
  globals.getComputedStyle = (element: Stub) => ({ color: String(element.style.color ?? "") });
  globals.ResizeObserver = class {
    observe() {}
  };
  return { element: (id: string) => document.getElementById(id), window };
}

/** Each node of `root`'s tree whose `class` attribute is `name`. */
function nodes(root: Stub, name: string): Stub[] {
  const found = root.attributes.get("class") === name ? [root] : [];
  return found.concat(...root.children.map((child) => nodes(child, name)));
}

test("hovering a kind's group and an entity shows each tooltip's display members through the door", () => {
  const { element, window } = page();
  // The page runs the script from its source, with the door from its source, as the panel writes both.
  const script = new Function("return (" + graphScript.toString() + ");")() as typeof graphScript;
  const door = new Function("return " + shown.toString() + ";")() as typeof shown;
  const sent: unknown[] = [];
  script({ postMessage: (message) => sent.push(message) }, door);

  window.fire("message", {
    data: {
      type: "graphData",
      colors: { decision: "red" },
      // The data holds a key; what is shown is the server's display member, masked, its bidi control still escaped here.
      data: {
        nodes: [
          {
            id: "D-01",
            kind: "decision",
            title: "Use ghp_TITLEu8jzPde0IgxLd6GncfBAepfJBd0Kh8o\u202eSQL",
            display: { id: "D-01", kind: "decision", title: "Use ‹masked›\u202eSQL" },
          },
        ],
        edges: [],
      },
      degrees: {},
    },
  });
  const tooltip = element("tooltip");
  const [group] = nodes(element("nodes-group"), "group-node");
  assert.ok(group, "the kind's group is drawn");
  group.fire("mouseenter", { clientX: 10, clientY: 50 });
  assert.equal(tooltip.textContent, "Decision: 1 entities\nClick to expand");
  assert.ok(!tooltip.classes.has("hidden"));
  assert.equal(tooltip.style.left, "24px");

  // Expanding the group draws its entity, whose hover names it, its title escaped, and what a click does.
  group.fire("click", { stopPropagation() {} });
  const [entity] = nodes(element("nodes-group"), "entity-node");
  assert.ok(entity, "the expanded group's entity is drawn");
  entity.fire("mouseenter", { clientX: 10, clientY: 50 });
  assert.equal(
    tooltip.textContent,
    "decision: D-01\nUse ‹masked›\\u{202e}SQL\nClick: highlight connections\nDouble-click: focus entity graph"
  );
  group.fire("mouseleave", {});
  assert.ok(tooltip.classes.has("hidden"));
  assert.deepEqual(sent, []);
});
