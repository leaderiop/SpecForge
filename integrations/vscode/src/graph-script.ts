/**
 * The graph webview's script. The panel writes this function's source into its page, under the page's nonce, and
 * calls it with the webview's API and the extension's own display door (`shown`, display.ts), so it names nothing
 * outside its own body but the page's globals. It runs in the page, so it is type-checked in the page's own program
 * (`tsc -p tsconfig.webview.json --noEmit`, with the DOM), and the extension host's program (tsconfig.json, Node, no
 * DOM) never sees it: a call with the wrong argument fails the client check, not a person's hover, and `document` in
 * host code still fails the host's.
 */

/** What the script sends the extension: a refresh, or a definition to open. */
export interface GraphHost {
  postMessage(message: unknown): void;
}

/** What a person reads of an entity: the server's display members, masked and escaped before any cut (D-27(4)). */
interface Shown {
  id: string;
  kind: string;
  title: string;
}

/** An entity of the graph, as the script keeps it: its data (`id`, `kind`, `title`, `file`, `line`), what it navigates
 * and matches by, and `shown`, what it shows. */
interface Entity {
  id: string;
  kind: string;
  title: string;
  file: string;
  line: number;
  shown: Shown;
}

/** A relationship between two entities: data it matches nodes by, and `shownLabel`, what it shows. */
interface Edge {
  source: string;
  target: string;
  label: string;
  shownLabel: string;
}

type NodeType = "group" | "groupExp" | "entity" | "badge" | "egoCenter" | "egoNeighbor" | "egoNeighborExp";

/** A node drawn: a kind's group, an entity, a "+N more" badge or an ego card. `shown` is what it shows of an entity
 * (of a group, its kind), `caption` a group's or a badge's own text. */
interface VisNode {
  id: string;
  kind: string;
  nodeType: NodeType;
  x: number;
  y: number;
  shown: Shown;
  title?: string;
  file?: string;
  line?: number;
  caption?: string;
  count?: number;
}

/** An edge drawn: between two entities, or the count of those between two groups. */
interface VisEdge extends Edge {
  etype: "entity" | "group";
  count?: number;
}

interface Point {
  x: number;
  y: number;
}

/** A node being dragged, and the children a group drags along. */
interface Drag {
  node: VisNode;
  startX: number;
  startY: number;
  origX: number;
  origY: number;
  moved: boolean;
  childOffsets?: { node: VisNode; dx: number; dy: number }[];
}

/** A node of the `specforge/graph` answer, in any of the spellings the script reads. */
interface RawNode {
  id?: string;
  name?: string;
  kind?: string;
  type?: string;
  entity_kind?: string;
  title?: string;
  description?: string;
  file?: string;
  source_file?: string;
  line?: number;
  source_line?: number;
  display?: { id?: string; kind?: string; title?: string };
}

/** An edge of the `specforge/graph` answer, in any of the spellings the script reads. */
interface RawEdge {
  source?: string;
  from?: string;
  target?: string;
  to?: string;
  label?: string;
  edge_type?: string;
  type?: string;
  display?: { label?: string };
}

/** The `specforge/graph` answer. */
interface RawGraph {
  nodes?: RawNode[];
  entities?: RawNode[];
  edges?: RawEdge[];
  relationships?: RawEdge[];
  graph?: { nodes?: RawNode[]; edges?: RawEdge[] };
}

export function graphScript(vscode: GraphHost, shown: (text: unknown) => string): void {
  /** The page's element `id`: the panel's template holds each one. */
  function element(id: string): HTMLElement {
    const found = document.getElementById(id);
    if (!found) {
      throw new Error("the graph page holds no #" + id);
    }
    return found;
  }


  // ===== Constants =====
  // Each kind's colour, resolved from the theme colour the extension names for its symbol kind.
  let KIND_COLORS: Record<string, string> = {};
  function resolveColors(colors: Record<string, string> | undefined) {
    const probe = document.createElement('span');
    document.body.appendChild(probe);
    KIND_COLORS = {};
    for (const [kind, css] of Object.entries(colors || {})) {
      probe.style.color = '';
      probe.style.color = css;
      KIND_COLORS[kind.toLowerCase()] = getComputedStyle(probe).color || '#888';
    }
    probe.remove();
  }

  // Group node dimensions
  const GW = 140, GH = 70, GRX = 12;
  // Entity node radius
  const ER = 12;
  // Ego card dimensions (center)
  const EGO_CW = 200, EGO_CH_BASE = 60, EGO_CR = 6;
  // Ego card dimensions (neighbor)
  const EGO_NW = 170, EGO_NH_BASE = 52, EGO_NR = 5;
  // Header strip height inside ego cards
  const EGO_HEADER_H = 18;
  // Max entities to show when a group is expanded
  const MAX_EXPAND = 40;
  // Radial layout: minimum gap between entity nodes
  const ENTITY_SPACING = 60;
  // Radial layout: base radius for entity ring around group center
  const RADIAL_BASE = 100;
  // Edge threshold: hide entity edges if too many
  const EDGE_VISIBILITY_THRESHOLD = 50;

  // ===== State =====
  let allNodes: Entity[] = [];
  let allEdges: Edge[] = [];
  let nodeMap = new Map<string, Entity>();       // id -> node
  let nodeKindMap = new Map<string, string>();   // id -> kind string
  const kindShown = new Map<string, string>();   // kind -> what a person reads of it (the server's display member)
  let kindGroups = new Map<string, Entity[]>();  // kind -> [node, ...]
  let entityDegree = new Map<string, number>();  // id -> degree count
  let expandedKinds = new Set<string>();
  let hiddenKinds = new Set<string>();   // kinds filtered out by toolbar
  let selectedEntityId: string | null = null;   // entity clicked for highlight mode
  let forcedVisible = new Set<string>();
  let showEntityEdges = true;    // edge toggle state
  // Ego mode: growing graph from a seed entity
  let egoCenter: string | null = null;          // seed entity id (enables ego mode)
  let egoExpanded = new Set<string>();   // entities whose neighbors are shown
  let egoPositions = new Map<string, Point>();  // id -> {x, y} cached positions
  let pendingFocus: string | null = null;       // entity id queued before data loaded
  let transform = { x: 0, y: 0, scale: 1 };
  let dragging: Drag | null = null;
  let panning = false;
  let panStart = { x: 0, y: 0 };
  let visNodes: VisNode[] = [];
  let visEdges: VisEdge[] = [];
  // posCache stores deterministic group positions so they remain stable
  let groupPosCache = new Map<string, Point>();

  // ===== DOM =====
  const svg = element('graph-svg');
  const graphRoot = element('graph-root');
  const edgesGroup = element('edges-group');
  const nodesGroup = element('nodes-group');
  const tooltip = element('tooltip');
  const loadingEl = element('loading-indicator');
  const emptyEl = element('empty-state');
  const errorEl = element('error-state');
  const errorMsg = element('error-message');
  const nodeCountEl = element('node-count');
  const filterBarEl = element('filter-bar');
  const btnCollapse = element('btn-collapse-all');
  const btnZoomIn = element('btn-zoom-in');
  const btnZoomOut = element('btn-zoom-out');
  const btnFit = element('btn-fit');
  const btnRefresh = element('btn-refresh');

  // ===== SVG helper =====
  function mkSvg(tag: string, attrs: Record<string, string | number>): SVGElement {
    const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const k in attrs) el.setAttribute(k, String(attrs[k]));
    return el;
  }

  function capitalize(s: string) {
    return s.split('_').map(function(w: string) { return w[0].toUpperCase() + w.slice(1); }).join(' ');
  }

  // color is a computed colour: rgb(r, g, b) or #rrggbb.
  function hexRgba(color: string, a: number) {
    const m = color.match(/\d+(\.\d+)?/g) ?? ['0', '0', '0'];
    if (color.startsWith('#')) {
      return 'rgba(' + parseInt(color.slice(1, 3), 16) + ',' + parseInt(color.slice(3, 5), 16) + ',' +
        parseInt(color.slice(5, 7), 16) + ',' + a + ')';
    }
    return 'rgba(' + m[0] + ',' + m[1] + ',' + m[2] + ',' + a + ')';
  }

  // Compute the intersection of a ray from the center of a rectangle to an
  // external point. Returns the point on the rectangle edge closest to (tx,ty).
  // cx,cy = rect center; hw,hh = half-width, half-height; tx,ty = target point.
  function rectEdgePoint(cx: number, cy: number, hw: number, hh: number, tx: number, ty: number): Point {
    var dx = tx - cx;
    var dy = ty - cy;
    if (dx === 0 && dy === 0) return { x: cx + hw, y: cy };
    // Scale factors for hitting each edge
    var sx = hw / (Math.abs(dx) || 1);
    var sy = hh / (Math.abs(dy) || 1);
    var s = Math.min(sx, sy);
    return { x: cx + dx * s, y: cy + dy * s };
  }

  // Compute the card height for an ego card based on content
  function egoCardHeight(hasTitle: boolean, isCenter: boolean) {
    var base = isCenter ? EGO_CH_BASE : EGO_NH_BASE;
    if (hasTitle) base += 14;
    return base;
  }

  // Deterministic hash (djb2)
  function hashStr(s: string) {
    let h = 5381;
    for (let i = 0; i < s.length; i++) {
      h = ((h << 5) + h + s.charCodeAt(i)) | 0;
    }
    return h;
  }

  // Deterministic pseudo-random [0,1) from integer seed
  function pseudoRand(seed: number) {
    let x = Math.abs(seed);
    x = ((x * 1103515245 + 12345) & 0x7fffffff);
    return (x % 10000) / 10000;
  }

  // ===== Parse graph data =====
  function parseGraphData(data: RawGraph | undefined, degrees: Record<string, number> | undefined) {
    allNodes = [];
    allEdges = [];
    nodeMap.clear();
    nodeKindMap.clear();
    kindShown.clear();
    kindGroups.clear();
    entityDegree.clear();

    if (!data) {
      emptyEl.classList.remove('hidden');
      return;
    }

    const rawN = data.nodes || data.entities || (data.graph && data.graph.nodes) || [];
    const rawE = data.edges || data.relationships || (data.graph && data.graph.edges) || [];

    for (const n of rawN) {
      const node: Entity = {
        id: n.id || n.name || '',
        kind: (n.kind || n.type || n.entity_kind || 'unknown').toLowerCase(),
        title: n.title || n.description || '',
        file: n.file || n.source_file || '',
        line: n.line || n.source_line || 0,
        shown: {
          id: (n.display && n.display.id) || '',
          kind: ((n.display && n.display.kind) || '').toLowerCase(),
          title: (n.display && n.display.title) || '',
        },
      };
      allNodes.push(node);
      kindShown.set(node.kind, node.shown.kind);
      nodeMap.set(node.id, node);
      nodeKindMap.set(node.id, node.kind);
      const group = kindGroups.get(node.kind) ?? [];
      group.push(node);
      kindGroups.set(node.kind, group);
    }

    for (const e of rawE) {
      allEdges.push({
        source: e.source || e.from || '',
        target: e.target || e.to || '',
        label: e.label || e.edge_type || e.type || '',
        shownLabel: (e.display && e.display.label) || '',
      });
    }

    entityDegree = new Map(Object.entries(degrees || {}));

    if (allNodes.length === 0) emptyEl.classList.remove('hidden');
  }

  // ===== Filter bar: kind toggle chips =====
  function buildFilterBar() {
    filterBarEl.innerHTML = '';
    const kinds = Array.from(kindGroups.keys()).sort();
    if (kinds.length === 0) {
      filterBarEl.classList.add('hidden');
      return;
    }
    filterBarEl.classList.remove('hidden');
    for (const kind of kinds) {
      const count = (kindGroups.get(kind) ?? []).length;
      const color = KIND_COLORS[kind] || '#888';
      const chip = document.createElement('button');
      chip.className = 'filter-chip' + (hiddenKinds.has(kind) ? ' filter-chip-off' : '');
      chip.dataset.kind = kind;
      const kindText = capitalize(kindShown.get(kind) || '');
      chip.title = shown(kindText + ' (' + count + ')');
      chip.style.setProperty('--chip-color', color);
      chip.textContent = shown(kindText + ' ' + count);
      chip.addEventListener('click', function() {
        if (hiddenKinds.has(kind)) {
          hiddenKinds.delete(kind);
          chip.classList.remove('filter-chip-off');
        } else {
          hiddenKinds.add(kind);
          expandedKinds.delete(kind);
          chip.classList.add('filter-chip-off');
        }
        groupPosCache.clear();
        recompute(false);
      });
      filterBarEl.appendChild(chip);
    }
  }

  // ===== Group layout: deterministic circular/grid for kind groups =====
  function layoutGroups(w: number, h: number) {
    const kinds = Array.from(kindGroups.keys()).filter(function(k) { return !hiddenKinds.has(k); }).sort();
    const count = kinds.length;
    if (count === 0) return;

    const cx = w / 2;
    const cy = h / 2;

    // Grid layout — use generous spacing, allow overflow for scroll/zoom
    const minCellW = GW + 40;
    const minCellH = GH + 40;
    const cols = Math.max(2, Math.min(6, Math.ceil(Math.sqrt(count * (w / h)))));
    const rows = Math.ceil(count / cols);
    const cellW = Math.max(minCellW, w / (cols + 1));
    const cellH = Math.max(minCellH, h / (rows + 1));
    const gridW = cols * cellW;
    const gridH = rows * cellH;
    const ox = cx - gridW / 2 + cellW / 2;
    const oy = cy - gridH / 2 + cellH / 2;
    for (let i = 0; i < count; i++) {
      const col = i % cols;
      const row = Math.floor(i / cols);
      const gid = '__grp_' + kinds[i];
      groupPosCache.set(gid, {
        x: ox + col * cellW,
        y: oy + row * cellH,
      });
    }
  }

  // ===== Radial layout for entities within an expanded group =====
  function layoutEntities(groupNode: VisNode, entities: VisNode[]) {
    const count = entities.length;
    if (count === 0) return;

    // Single entity: place right below group
    if (count === 1) {
      entities[0].x = groupNode.x;
      entities[0].y = groupNode.y + GH / 2 + ENTITY_SPACING;
      return;
    }

    // Compute radius so entities have at least ENTITY_SPACING between them
    // circumference = 2*pi*r >= count * spacing
    const minRadius = (count * ENTITY_SPACING) / (2 * Math.PI);
    const radius = Math.max(RADIAL_BASE, minRadius);

    // Sort entities deterministically by hash so positions are stable
    const sorted = entities.slice().sort(function(a, b) {
      return hashStr(a.id) - hashStr(b.id);
    });

    for (let i = 0; i < sorted.length; i++) {
      const angle = (2 * Math.PI * i) / sorted.length - Math.PI / 2;
      sorted[i].x = groupNode.x + radius * Math.cos(angle);
      sorted[i].y = groupNode.y + radius * Math.sin(angle);
    }
  }

  // ===== Ego graph: focused entity + its direct neighbors =====
  function getNeighbors(entityId: string) {
    const neighbors = new Map<string, { node: Entity; labels: string[] }>(); // id -> { node, labels }
    function add(id: string, label: string) {
      const node = nodeMap.get(id);
      if (!node) return;
      const found = neighbors.get(id) ?? { node: node, labels: [] };
      found.labels.push(label);
      neighbors.set(id, found);
    }
    for (const e of allEdges) {
      if (e.source === entityId) add(e.target, e.label);
      if (e.target === entityId) add(e.source, e.label);
    }
    return neighbors;
  }

  function placeNeighborsAround(parentId: string, parentX: number, parentY: number) {
    const neighbors = getNeighbors(parentId);
    const newNeighbors: { id: string; node: Entity }[] = [];
    for (const [nid, info] of neighbors) {
      if (egoPositions.has(nid)) continue;
      newNeighbors.push({ id: nid, node: info.node });
    }
    if (newNeighbors.length === 0) return;
    newNeighbors.sort(function(a, b) { return hashStr(a.id) - hashStr(b.id); });
    const count = newNeighbors.length;
    // Cards are ~200px wide so we need more spacing than circles
    const radius = Math.max(240, (count * 110) / (2 * Math.PI));
    var baseAngle = pseudoRand(hashStr(parentId)) * 2 * Math.PI;
    for (var i = 0; i < count; i++) {
      var angle = baseAngle + (2 * Math.PI * i) / count;
      egoPositions.set(newNeighbors[i].id, {
        x: parentX + radius * Math.cos(angle),
        y: parentY + radius * Math.sin(angle),
      });
    }
  }

  function computeEgoGraph() {
    visNodes = [];
    visEdges = [];
    const centerId = egoCenter;
    if (centerId === null || !nodeMap.has(centerId)) return;

    // Ensure center has a position
    var rect = svg.getBoundingClientRect();
    var centerPos = egoPositions.get(centerId) ?? { x: (rect.width || 800) / 2, y: (rect.height || 600) / 2 };
    egoPositions.set(centerId, centerPos);

    // Place neighbors for center and all expanded nodes
    placeNeighborsAround(centerId, centerPos.x, centerPos.y);
    for (var eid of egoExpanded) {
      var epos = egoPositions.get(eid);
      if (epos) placeNeighborsAround(eid, epos.x, epos.y);
    }

    // Collect all visible entity IDs: center + neighbors of center + neighbors of expanded
    var visibleIds = new Set<string>();
    visibleIds.add(centerId);
    var centerNeighbors = getNeighbors(centerId);
    for (var nid of centerNeighbors.keys()) visibleIds.add(nid);
    for (var eid of egoExpanded) {
      visibleIds.add(eid);
      var expNeighbors = getNeighbors(eid);
      for (var nid of expNeighbors.keys()) visibleIds.add(nid);
    }

    // Build vis nodes
    for (var id of visibleIds) {
      var node = nodeMap.get(id);
      var pos = egoPositions.get(id);
      if (!node || !pos) continue;
      var isCenter = id === centerId;
      var isExpanded = egoExpanded.has(id);
      visNodes.push({
        id: node.id, kind: node.kind, title: node.title,
        file: node.file, line: node.line, shown: node.shown,
        nodeType: isCenter ? 'egoCenter' : (isExpanded ? 'egoNeighborExp' : 'egoNeighbor'),
        x: pos.x, y: pos.y,
      });
    }

    // Edges between visible entities
    for (var e of allEdges) {
      if (visibleIds.has(e.source) && visibleIds.has(e.target)) {
        visEdges.push({ source: e.source, target: e.target, label: e.label, shownLabel: e.shownLabel, etype: 'entity' });
      }
    }

    nodeCountEl.textContent = shown(visNodes.length + ' entities | Click to expand neighbors');
  }

  // ===== Compute visible nodes and edges =====
  function computeVisible() {
    visNodes = [];
    visEdges = [];
    const visEntIds = new Set<string>();

    // 1. Kind group nodes (skip hidden kinds)
    for (const [kind, ents] of kindGroups) {
      if (hiddenKinds.has(kind)) continue;
      const expanded = expandedKinds.has(kind);
      const gid = '__grp_' + kind;
      const pos = groupPosCache.get(gid) || { x: 400, y: 300 };
      const groupNode: VisNode = {
        id: gid,
        kind: kind,
        shown: { id: '', kind: kindShown.get(kind) || '', title: '' },
        caption: capitalize(kindShown.get(kind) || ''),
        count: ents.length,
        nodeType: expanded ? 'groupExp' : 'group',
        x: pos.x,
        y: pos.y,
      };
      visNodes.push(groupNode);

      if (expanded) {
        // Select top entities by degree + forced visible
        const sorted = ents.slice().sort(function(a, b) {
          return (entityDegree.get(b.id) || 0) - (entityDegree.get(a.id) || 0);
        });
        const shown = sorted.slice(0, MAX_EXPAND);
        for (const ent of ents) {
          if (forcedVisible.has(ent.id) && !shown.find(function(s) { return s.id === ent.id; })) {
            shown.push(ent);
          }
        }

        // Create entity vis nodes
        const entityVisNodes: VisNode[] = [];
        for (const ent of shown) {
          const en: VisNode = {
            id: ent.id,
            kind: ent.kind,
            title: ent.title,
            file: ent.file,
            line: ent.line,
            shown: ent.shown,
            nodeType: 'entity',
            x: 0,
            y: 0,
          };
          entityVisNodes.push(en);
          visEntIds.add(ent.id);
        }

        // Deterministic radial layout around the group center
        layoutEntities(groupNode, entityVisNodes);

        for (const en of entityVisNodes) {
          visNodes.push(en);
        }

        // "+N more" badge if there are hidden entities
        if (ents.length > shown.length) {
          const remaining = ents.length - shown.length;
          visNodes.push({
            id: '__badge_' + kind,
            kind: kind,
            shown: groupNode.shown,
            caption: '+' + remaining,
            nodeType: 'badge',
            x: groupNode.x,
            y: groupNode.y + GH / 2 + 24,
          });
        }
      }
    }

    // 2. Entity-to-entity edges (only when BOTH endpoints are visible)
    let entityEdgeCount = 0;
    for (const e of allEdges) {
      if (visEntIds.has(e.source) && visEntIds.has(e.target)) {
        visEdges.push({
          source: e.source,
          target: e.target,
          label: e.label,
          shownLabel: e.shownLabel,
          etype: 'entity',
        });
        entityEdgeCount++;
      }
    }

    // Auto-hide entity edges if too many
    if (entityEdgeCount > EDGE_VISIBILITY_THRESHOLD) {
      showEntityEdges = false;
    }

    // 3. Aggregated group edges (between collapsed groups)
    const groupEdgeCounts = new Map<string, number>();
    for (const e of allEdges) {
      // Skip edges where both endpoints are visible as entities
      if (visEntIds.has(e.source) && visEntIds.has(e.target)) continue;
      const sk = nodeKindMap.get(e.source);
      const tk = nodeKindMap.get(e.target);
      if (!sk || !tk || sk === tk) continue;
      if (hiddenKinds.has(sk) || hiddenKinds.has(tk)) continue;
      const key = sk + '->' + tk;
      groupEdgeCounts.set(key, (groupEdgeCounts.get(key) || 0) + 1);
    }
    for (const [key, cnt] of groupEdgeCounts) {
      const parts = key.split('->');
      visEdges.push({
        source: '__grp_' + parts[0],
        target: '__grp_' + parts[1],
        label: String(cnt),
        shownLabel: String(cnt),
        etype: 'group',
        count: cnt,
      });
    }

    const hiddenCount = hiddenKinds.size > 0 ? ' | ' + hiddenKinds.size + ' kinds hidden' : '';
    nodeCountEl.textContent = shown(allNodes.length + ' entities, ' + allEdges.length + ' edges | ' + visNodes.length + ' visible' + hiddenCount);
  }

  // ===== Compute edges connected to a specific entity (for highlight mode) =====
  function getConnectedIds(entityId: string) {
    const connected = new Set<string>();
    connected.add(entityId);
    for (const e of allEdges) {
      if (e.source === entityId) connected.add(e.target);
      if (e.target === entityId) connected.add(e.source);
    }
    return connected;
  }

  // ===== Render =====
  function render() {
    edgesGroup.innerHTML = '';
    nodesGroup.innerHTML = '';

    const nmap = new Map<string, VisNode>();
    for (const n of visNodes) nmap.set(n.id, n);

    // Determine highlight set
    const connectedIds = selectedEntityId !== null ? getConnectedIds(selectedEntityId) : null;
    const highlightMode = connectedIds !== null;

    // Render group boundaries (faint dashed circles around expanded groups)
    for (const n of visNodes) {
      if (n.nodeType === 'groupExp') {
        // Find max radius of child entities
        let maxDist = 0;
        for (const vn of visNodes) {
          if (vn.nodeType === 'entity' && vn.kind === n.kind) {
            const dx = vn.x - n.x;
            const dy = vn.y - n.y;
            const dist = Math.sqrt(dx * dx + dy * dy);
            if (dist > maxDist) maxDist = dist;
          }
        }
        if (maxDist > 0) {
          const boundaryR = maxDist + ER + 20;
          const color = KIND_COLORS[n.kind] || '#888';
          const circle = mkSvg('circle', {
            cx: n.x,
            cy: n.y,
            r: boundaryR,
            class: 'group-boundary',
            stroke: color,
          });
          if (highlightMode && !connectedIds.has('__grp_' + n.kind)) {
            circle.classList.add('dimmed');
          }
          edgesGroup.appendChild(circle);
        }
      }
    }

    // Render edges
    for (const e of visEdges) {
      const src = nmap.get(e.source);
      const tgt = nmap.get(e.target);
      if (!src || !tgt || src.id === tgt.id) continue;

      const isGroup = e.etype === 'group';
      const isEntity = e.etype === 'entity';

      // Skip entity edges if toggled off
      if (isEntity && !showEntityEdges) continue;

      // Determine if this edge should be dimmed in highlight mode
      let dimEdge = false;
      if (highlightMode) {
        if (isEntity) {
          dimEdge = !connectedIds.has(e.source) || !connectedIds.has(e.target);
        } else {
          // Group edges: dim if neither group contains a connected entity
          dimEdge = true;
        }
      }

      const srcIsGroup = src.nodeType === 'group' || src.nodeType === 'groupExp';
      const tgtIsGroup = tgt.nodeType === 'group' || tgt.nodeType === 'groupExp';
      const srcIsEgo = src.nodeType === 'egoCenter' || src.nodeType === 'egoNeighbor' || src.nodeType === 'egoNeighborExp';
      const tgtIsEgo = tgt.nodeType === 'egoCenter' || tgt.nodeType === 'egoNeighbor' || tgt.nodeType === 'egoNeighborExp';

      // Compute edge start/end points based on node shape
      var x1, y1, x2, y2;
      if (srcIsEgo) {
        var srcCenter = src.nodeType === 'egoCenter';
        var srcHW = (srcCenter ? EGO_CW : EGO_NW) / 2;
        var srcHH = egoCardHeight(!!src.title, srcCenter) / 2;
        var sp = rectEdgePoint(src.x, src.y, srcHW, srcHH, tgt.x, tgt.y);
        x1 = sp.x; y1 = sp.y;
      } else if (srcIsGroup) {
        var dx0 = tgt.x - src.x;
        var dy0 = tgt.y - src.y;
        var d0 = Math.sqrt(dx0 * dx0 + dy0 * dy0) || 1;
        x1 = src.x + (dx0 / d0) * (GW / 2);
        y1 = src.y + (dy0 / d0) * (GW / 2);
      } else {
        var dx0 = tgt.x - src.x;
        var dy0 = tgt.y - src.y;
        var d0 = Math.sqrt(dx0 * dx0 + dy0 * dy0) || 1;
        x1 = src.x + (dx0 / d0) * ER;
        y1 = src.y + (dy0 / d0) * ER;
      }

      if (tgtIsEgo) {
        var tgtCenter = tgt.nodeType === 'egoCenter';
        var tgtHW = (tgtCenter ? EGO_CW : EGO_NW) / 2;
        var tgtHH = egoCardHeight(!!tgt.title, tgtCenter) / 2;
        var tp = rectEdgePoint(tgt.x, tgt.y, tgtHW, tgtHH, src.x, src.y);
        x2 = tp.x; y2 = tp.y;
      } else if (tgtIsGroup) {
        var dx0 = tgt.x - src.x;
        var dy0 = tgt.y - src.y;
        var d0 = Math.sqrt(dx0 * dx0 + dy0 * dy0) || 1;
        x2 = tgt.x - (dx0 / d0) * (GW / 2);
        y2 = tgt.y - (dy0 / d0) * (GW / 2);
      } else {
        var dx0 = tgt.x - src.x;
        var dy0 = tgt.y - src.y;
        var d0 = Math.sqrt(dx0 * dx0 + dy0 * dy0) || 1;
        x2 = tgt.x - (dx0 / d0) * ER;
        y2 = tgt.y - (dy0 / d0) * ER;
      }

      // Quadratic bezier control point (perpendicular offset for curved edges)
      const mx = (x1 + x2) / 2;
      const my = (y1 + y2) / 2;
      const edgeDist = Math.sqrt((x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1));
      // Offset perpendicular to the edge direction; use hash for consistent side
      const curveSign = (hashStr(e.source + e.target) % 2 === 0) ? 1 : -1;
      const curveAmount = isGroup ? edgeDist * 0.08 : edgeDist * 0.12;
      const nx = -(y2 - y1) / (edgeDist || 1);
      const ny = (x2 - x1) / (edgeDist || 1);
      const cpx = mx + nx * curveAmount * curveSign;
      const cpy = my + ny * curveAmount * curveSign;

      const pathD = 'M ' + x1 + ' ' + y1 + ' Q ' + cpx + ' ' + cpy + ' ' + x2 + ' ' + y2;

      const inEgo = !!egoCenter;
      const sw = isGroup ? Math.min(1.5 + Math.log(e.count || 1) * 0.7, 5) : (inEgo ? 1.5 : 1);
      const edgeClass = isGroup ? 'edge-group' : 'edge';

      const pathEl = mkSvg('path', {
        d: pathD,
        class: edgeClass,
        'stroke-width': sw,
        'marker-end': 'url(#arrowhead)',
      });

      if (inEgo && isEntity) {
        pathEl.style.opacity = '0.5';
      }

      if (dimEdge) {
        pathEl.classList.add('dimmed');
      } else if (highlightMode && isEntity) {
        pathEl.classList.add('highlighted-edge');
      }

      edgesGroup.appendChild(pathEl);

      // Invisible hit area for hover
      const hitEl = mkSvg('path', {
        d: pathD,
        class: 'edge-hit',
      });
      hitEl.addEventListener('mouseenter', function(ev) {
        const text = isGroup ? (e.count + ' relationships') : e.shownLabel;
        showTooltip(ev.clientX, ev.clientY, [text]);
        pathEl.classList.add('edge-hover');
      });
      hitEl.addEventListener('mouseleave', function() {
        hideTooltip();
        pathEl.classList.remove('edge-hover');
      });
      edgesGroup.appendChild(hitEl);

      // Edge label in ego mode (show relationship name)
      if (inEgo && isEntity && e.label) {
        const labelEl = mkSvg('text', {
          x: cpx,
          y: cpy - 5,
          class: 'edge-label',
          'text-anchor': 'middle',
        });
        labelEl.textContent = shown(e.shownLabel);
        edgesGroup.appendChild(labelEl);
      }

      // Count label for group edges
      if (isGroup && (e.count ?? 0) > 1) {
        const labelEl = mkSvg('text', {
          x: cpx,
          y: cpy - 4,
          class: 'edge-count',
          'text-anchor': 'middle',
        });
        labelEl.textContent = shown(e.count);
        if (dimEdge) labelEl.classList.add('dimmed');
        edgesGroup.appendChild(labelEl);
      }
    }

    // Edge toggle indicator (shows when entity edges are hidden)
    const entityEdgeCount = visEdges.filter(function(e) { return e.etype === 'entity'; }).length;
    if (entityEdgeCount > 0) {
      renderEdgeToggle(entityEdgeCount);
    }

    // Render nodes
    for (const n of visNodes) {
      const dimNode = highlightMode && n.nodeType === 'entity' && !connectedIds.has(n.id);
      const dimGroup = highlightMode && (n.nodeType === 'group' || n.nodeType === 'groupExp');

      if (n.nodeType === 'group' || n.nodeType === 'groupExp') {
        renderGroup(n, dimGroup);
      } else if (n.nodeType === 'badge') {
        renderBadge(n, highlightMode);
      } else if (n.nodeType === 'egoCenter') {
        renderEgoCenter(n);
      } else if (n.nodeType === 'egoNeighbor' || n.nodeType === 'egoNeighborExp') {
        renderEgoNeighbor(n);
      } else {
        renderEntity(n, dimNode);
      }
    }

    // Ego mode: render "Back" button
    if (egoCenter) {
      renderBackButton();
    }

    applyTransform();
  }

  function renderEgoCenter(n: VisNode) {
    const color = KIND_COLORS[n.kind] || '#888';
    const hasTitle = !!n.title;
    const cardW = EGO_CW;
    const cardH = egoCardHeight(hasTitle, true);
    const hw = cardW / 2;
    const hh = cardH / 2;
    const deg = entityDegree.get(n.id) || 0;

    const g = mkSvg('g', { class: 'ego-card ego-card--center', transform: 'translate(' + n.x + ',' + n.y + ')' });

    // Card background (centered on node position)
    const bg = mkSvg('rect', {
      x: -hw, y: -hh, width: cardW, height: cardH,
      rx: EGO_CR, ry: EGO_CR,
      class: 'ego-card-bg',
      stroke: color,
    });
    g.appendChild(bg);

    // Colored header strip
    const header = mkSvg('rect', {
      x: -hw, y: -hh, width: cardW, height: EGO_HEADER_H,
      rx: EGO_CR, ry: EGO_CR,
      class: 'ego-card-header',
      fill: color, opacity: 0.85,
    });
    g.appendChild(header);
    // Cover bottom corners of header so only top is rounded
    const headerPatch = mkSvg('rect', {
      x: -hw, y: -hh + EGO_HEADER_H - EGO_CR,
      width: cardW, height: EGO_CR,
      fill: color, opacity: 0.85,
      class: 'ego-card-header',
    });
    g.appendChild(headerPatch);

    // Kind label in header
    const kindLabel = mkSvg('text', {
      x: -hw + 8, y: -hh + 13,
      class: 'ego-card-kind',
    });
    kindLabel.textContent = shown(capitalize(n.shown.kind));
    g.appendChild(kindLabel);

    // Entity ID
    var yPos = -hh + EGO_HEADER_H + 14;
    const idLabel = mkSvg('text', {
      x: -hw + 8, y: yPos,
      class: 'ego-card-id',
    });
    idLabel.textContent = shown(n.shown.id);
    g.appendChild(idLabel);

    // Title (if present)
    if (n.shown.title) {
      yPos += 14;
      const titleLabel = mkSvg('text', {
        x: -hw + 8, y: yPos,
        class: 'ego-card-title',
      });
      var title = n.shown.title;
      var displayTitle = title.length > 28 ? title.slice(0, 26) + '..' : title;
      titleLabel.textContent = shown(displayTitle);
      g.appendChild(titleLabel);
    }

    // Connection count
    yPos += 12;
    const metaLabel = mkSvg('text', {
      x: -hw + 8, y: yPos,
      class: 'ego-card-meta',
    });
    metaLabel.textContent = shown(deg + ' connection' + (deg !== 1 ? 's' : ''));
    g.appendChild(metaLabel);

    g.addEventListener('dblclick', function(ev) {
      ev.stopPropagation();
      var nd = nodeMap.get(n.id); vscode.postMessage({ type: 'openEntity', file: nd && nd.file, line: nd && nd.line });
    });
    g.addEventListener('mouseenter', function(ev) {
      showTooltip(ev.clientX, ev.clientY, [n.shown.kind + ': ' + n.shown.id, n.shown.title, 'Double-click: go to definition']);
    });
    g.addEventListener('mouseleave', hideTooltip);
    nodesGroup.appendChild(g);
  }

  function renderEgoNeighbor(n: VisNode) {
    const color = KIND_COLORS[n.kind] || '#888';
    const hasTitle = !!n.title;
    const cardW = EGO_NW;
    const cardH = egoCardHeight(hasTitle, false);
    const hw = cardW / 2;
    const hh = cardH / 2;
    const isExp = egoExpanded.has(n.id);
    const deg = entityDegree.get(n.id) || 0;

    const g = mkSvg('g', { class: 'ego-card', transform: 'translate(' + n.x + ',' + n.y + ')' });

    // Card background
    const bg = mkSvg('rect', {
      x: -hw, y: -hh, width: cardW, height: cardH,
      rx: EGO_NR, ry: EGO_NR,
      class: 'ego-card-bg' + (isExp ? ' expanded' : ''),
      stroke: color,
    });
    g.appendChild(bg);

    // Colored header strip
    const header = mkSvg('rect', {
      x: -hw, y: -hh, width: cardW, height: EGO_HEADER_H,
      rx: EGO_NR, ry: EGO_NR,
      class: 'ego-card-header',
      fill: color, opacity: 0.75,
    });
    g.appendChild(header);
    // Patch to square off bottom corners of header
    const headerPatch = mkSvg('rect', {
      x: -hw, y: -hh + EGO_HEADER_H - EGO_NR,
      width: cardW, height: EGO_NR,
      fill: color, opacity: 0.75,
      class: 'ego-card-header',
    });
    g.appendChild(headerPatch);

    // Kind label in header
    const kindLabel = mkSvg('text', {
      x: -hw + 7, y: -hh + 13,
      class: 'ego-card-kind',
    });
    kindLabel.textContent = shown(capitalize(n.shown.kind));
    g.appendChild(kindLabel);

    // Expanded indicator in header (right side)
    if (isExp) {
      const expInd = mkSvg('text', {
        x: hw - 8, y: -hh + 13,
        'text-anchor': 'end',
        class: 'ego-card-kind',
      });
      expInd.textContent = '\u25BC'; // down-pointing triangle
      g.appendChild(expInd);
    }

    // Entity ID
    var yPos = -hh + EGO_HEADER_H + 13;
    const idLabel = mkSvg('text', {
      x: -hw + 7, y: yPos,
      class: 'ego-card-id',
    });
    idLabel.textContent = shown(n.shown.id);
    g.appendChild(idLabel);

    // Title (if present)
    if (n.shown.title) {
      yPos += 13;
      const titleLabel = mkSvg('text', {
        x: -hw + 7, y: yPos,
        class: 'ego-card-title',
      });
      var title = n.shown.title;
      var displayTitle = title.length > 24 ? title.slice(0, 22) + '..' : title;
      titleLabel.textContent = shown(displayTitle);
      g.appendChild(titleLabel);
    }

    // Connection count
    yPos += 11;
    const metaLabel = mkSvg('text', {
      x: -hw + 7, y: yPos,
      class: 'ego-card-meta',
    });
    metaLabel.textContent = shown(deg + ' connection' + (deg !== 1 ? 's' : ''));
    g.appendChild(metaLabel);

    g.addEventListener('mouseenter', function(ev) {
      showTooltip(ev.clientX, ev.clientY, [
        n.shown.kind + ': ' + n.shown.id,
        n.shown.title,
        'Click: ' + (isExp ? 'collapse' : 'expand') + ' neighbors',
        'Double-click: go to definition',
      ]);
    });
    g.addEventListener('mouseleave', hideTooltip);
    g.addEventListener('click', function(ev) {
      ev.stopPropagation();
      if (dragging && dragging.moved) return;
      expandEgoNode(n.id);
    });
    g.addEventListener('dblclick', function(ev) {
      ev.stopPropagation();
      var nd = nodeMap.get(n.id); vscode.postMessage({ type: 'openEntity', file: nd && nd.file, line: nd && nd.line });
    });
    g.addEventListener('mousedown', function(ev) {
      if (ev.button === 0) {
        ev.stopPropagation();
        dragging = { node: n, startX: ev.clientX, startY: ev.clientY, origX: n.x, origY: n.y, moved: false };
      }
    });
    nodesGroup.appendChild(g);
  }

  function renderBackButton() {
    const g = mkSvg('g', { class: 'edge-toggle' });
    const bx = (-transform.x + 10) / transform.scale;
    const by = (-transform.y + 44) / transform.scale;
    g.setAttribute('transform', 'translate(' + bx + ',' + by + ')');
    const label = '\u2190 Back to overview';
    const tw = 110;
    const rect = mkSvg('rect', { x: 0, y: -12, width: tw, height: 24, rx: 4, fill: 'rgba(66,133,244,0.2)', stroke: 'rgba(66,133,244,0.5)', 'stroke-width': 1 });
    const text = mkSvg('text', { x: tw / 2, y: 1 });
    text.textContent = shown(label);
    g.appendChild(rect); g.appendChild(text);
    g.addEventListener('click', function(ev) { ev.stopPropagation(); exitEgoMode(); });
    nodesGroup.appendChild(g);
  }

  function renderEdgeToggle(count: number) {
    // Place a small toggle button in the top-left of the graph
    const g = mkSvg('g', { class: 'edge-toggle' });
    // Position in graph coordinates near top-left, accounting for transform
    const bx = (-transform.x + 10) / transform.scale;
    const by = (-transform.y + 44) / transform.scale;
    g.setAttribute('transform', 'translate(' + bx + ',' + by + ')');

    const label = showEntityEdges ? 'Hide ' + count + ' edges' : 'Show ' + count + ' edges';
    const textWidth = label.length * 5.5 + 16;
    const rect = mkSvg('rect', {
      x: 0,
      y: -10,
      width: textWidth,
      height: 20,
      rx: 4,
      fill: showEntityEdges ? 'rgba(128,128,128,0.2)' : 'rgba(66,133,244,0.2)',
      stroke: showEntityEdges ? 'rgba(128,128,128,0.4)' : 'rgba(66,133,244,0.5)',
      'stroke-width': 1,
    });
    const text = mkSvg('text', {
      x: textWidth / 2,
      y: 0,
    });
    text.textContent = shown(label);

    g.appendChild(rect);
    g.appendChild(text);
    g.addEventListener('click', function(ev) {
      ev.stopPropagation();
      showEntityEdges = !showEntityEdges;
      render();
    });
    nodesGroup.appendChild(g);
  }

  function renderGroup(n: VisNode, dimmed: boolean) {
    const g = mkSvg('g', {
      class: 'group-node',
      transform: 'translate(' + n.x + ',' + n.y + ')',
    });
    if (dimmed) g.style.opacity = '0.25';

    const color = KIND_COLORS[n.kind] || '#888';
    const expanded = n.nodeType === 'groupExp';

    const rect = mkSvg('rect', {
      x: -GW / 2,
      y: -GH / 2,
      width: GW,
      height: GH,
      rx: GRX,
      ry: GRX,
      fill: expanded ? hexRgba(color, 0.06) : hexRgba(color, 0.18),
      stroke: color,
      'stroke-width': expanded ? 1.5 : 2,
      'stroke-dasharray': expanded ? '6,3' : 'none',
    });
    if (n.id === selectedEntityId) {
      rect.setAttribute('class', 'selected');
    }

    // Kind abbreviation in top-left
    const abbr = mkSvg('text', {
      x: -GW / 2 + 10,
      y: -GH / 2 + 15,
      class: 'group-kind-abbr',
    });
    abbr.textContent = shown(n.shown.kind.slice(0, 3).toUpperCase());
    abbr.style.fill = color;

    // Toggle icon in top-right
    const toggleIcon = mkSvg('text', {
      x: GW / 2 - 14,
      y: -GH / 2 + 15,
      class: 'group-toggle',
      'text-anchor': 'middle',
    });
    toggleIcon.textContent = shown(expanded ? '\u25B4' : '\u25BE');
    toggleIcon.style.fill = color;

    // Name label
    const label = mkSvg('text', {
      y: 2,
      'text-anchor': 'middle',
      class: 'group-text',
    });
    label.textContent = shown(n.caption);
    label.style.fill = color;

    // Count
    const cnt = mkSvg('text', {
      y: 20,
      'text-anchor': 'middle',
      class: 'group-count',
    });
    cnt.textContent = shown(n.count + (expanded ? ' expanded' : ' entities'));

    g.appendChild(rect);
    g.appendChild(abbr);
    g.appendChild(toggleIcon);
    g.appendChild(label);
    g.appendChild(cnt);

    g.addEventListener('mouseenter', function(ev) {
      showTooltip(ev.clientX, ev.clientY, [
        capitalize(n.shown.kind) + ': ' + n.count + ' entities',
        'Click to ' + (expanded ? 'collapse' : 'expand'),
      ]);
    });
    g.addEventListener('mouseleave', function() {
      hideTooltip();
    });
    g.addEventListener('click', function(ev) {
      ev.stopPropagation();
      if (dragging && dragging.moved) return;
      toggleKind(n.kind);
    });
    g.addEventListener('mousedown', function(ev) {
      if (ev.button === 0) {
        ev.stopPropagation();
        dragging = { node: n, startX: ev.clientX, startY: ev.clientY, origX: n.x, origY: n.y, moved: false };
      }
    });

    nodesGroup.appendChild(g);
  }

  function renderEntity(n: VisNode, dimmed: boolean) {
    const g = mkSvg('g', {
      class: 'entity-node',
      transform: 'translate(' + n.x + ',' + n.y + ')',
    });
    if (dimmed) g.classList.add('dimmed');

    const color = KIND_COLORS[n.kind] || '#888';
    const isSel = n.id === selectedEntityId;

    const circle = mkSvg('circle', {
      r: ER,
      fill: color,
      class: 'entity-circle' + (isSel ? ' selected' : ''),
      opacity: 0.85,
    });

    // Single letter abbreviation
    const abbr = mkSvg('text', {
      y: 4,
      'text-anchor': 'middle',
      class: 'entity-kind-abbr',
    });
    abbr.textContent = shown((n.shown.kind || '?')[0].toUpperCase());

    // Label below
    const lbl = mkSvg('text', {
      y: ER + 14,
      'text-anchor': 'middle',
      class: 'entity-label',
    });
    const id = n.shown.id;
    const displayId = id.length > 20 ? id.slice(0, 18) + '..' : id;
    lbl.textContent = shown(displayId);

    g.appendChild(circle);
    g.appendChild(abbr);
    g.appendChild(lbl);

    g.addEventListener('mouseenter', function(ev) {
      showTooltip(ev.clientX, ev.clientY, [
        n.shown.kind + ': ' + n.shown.id,
        n.shown.title,
        'Click: highlight connections',
        'Double-click: focus entity graph',
      ]);
    });
    g.addEventListener('mouseleave', function() {
      hideTooltip();
    });
    g.addEventListener('click', function(ev) {
      ev.stopPropagation();
      if (dragging && dragging.moved) return;
      // Toggle highlight mode
      if (selectedEntityId === n.id) {
        selectedEntityId = null;
      } else {
        selectedEntityId = n.id;
      }
      render();
    });
    g.addEventListener('dblclick', function(ev) {
      ev.stopPropagation();
      enterEgoMode(n.id);
    });
    g.addEventListener('mousedown', function(ev) {
      if (ev.button === 0) {
        ev.stopPropagation();
        dragging = { node: n, startX: ev.clientX, startY: ev.clientY, origX: n.x, origY: n.y, moved: false };
      }
    });

    nodesGroup.appendChild(g);
  }

  function renderBadge(n: VisNode, dimmed: boolean) {
    const g = mkSvg('g', {
      class: 'badge-node',
      transform: 'translate(' + n.x + ',' + n.y + ')',
    });
    if (dimmed) g.style.opacity = '0.2';

    const color = KIND_COLORS[n.kind] || '#888';
    const rect = mkSvg('rect', {
      x: -28,
      y: -11,
      width: 56,
      height: 22,
      rx: 11,
      ry: 11,
      fill: hexRgba(color, 0.12),
      stroke: color,
      'stroke-width': 1,
      'stroke-dasharray': '3,2',
    });
    const t = mkSvg('text', {
      y: 4,
      'text-anchor': 'middle',
      class: 'badge-text',
    });
    t.textContent = shown(n.caption);
    t.style.fill = color;

    g.appendChild(rect);
    g.appendChild(t);

    g.addEventListener('click', function(ev) {
      ev.stopPropagation();
      // Clicking badge could expand more — for now, tooltip
      showTooltip(ev.clientX, ev.clientY, [n.caption + ' more ' + capitalize(n.shown.kind) + ' entities']);
    });
    g.addEventListener('mousedown', function(ev) {
      if (ev.button === 0) {
        ev.stopPropagation();
        dragging = { node: n, startX: ev.clientX, startY: ev.clientY, origX: n.x, origY: n.y, moved: false };
      }
    });

    nodesGroup.appendChild(g);
  }

  // ===== Ego mode entry/exit =====
  function enterEgoMode(entityId: string) {
    if (!egoCenter) {
      egoCenter = entityId;
      egoExpanded.clear();
      egoPositions.clear();
    }
    egoExpanded.add(entityId);
    selectedEntityId = entityId;
    computeEgoGraph();
    render();
    if (egoExpanded.size === 1) {
      setTimeout(fitToView, 30);
    }
  }

  function expandEgoNode(entityId: string) {
    if (egoExpanded.has(entityId)) {
      egoExpanded.delete(entityId);
    } else {
      egoExpanded.add(entityId);
    }
    computeEgoGraph();
    render();
  }

  function exitEgoMode() {
    egoCenter = null;
    egoExpanded.clear();
    egoPositions.clear();
    selectedEntityId = null;
    recompute(false);
  }

  // ===== Interaction =====
  function toggleKind(kind: string) {
    if (expandedKinds.has(kind)) {
      expandedKinds.delete(kind);
      // Deselect any selected entity in this kind
      if (selectedEntityId) {
        const selKind = nodeKindMap.get(selectedEntityId);
        if (selKind === kind) selectedEntityId = null;
      }
    } else {
      expandedKinds.add(kind);
    }
    // Reset entity edge visibility for fresh computation
    showEntityEdges = true;
    recompute(true);
  }

  function collapseAll() {
    egoCenter = null;
    egoExpanded.clear();
    egoPositions.clear();
    expandedKinds.clear();
    forcedVisible.clear();
    selectedEntityId = null;
    showEntityEdges = true;
    groupPosCache.clear();
    recompute(false);
  }

  // isIncremental: true = expand/collapse (preserve viewport)
  //                false = fresh load or collapse-all (fit to view)
  function recompute(isIncremental: boolean) {
    const rect = svg.getBoundingClientRect();
    const w = rect.width || 800;
    const h = rect.height || 600;

    if (egoCenter) {
      computeEgoGraph();
      render();
      if (!isIncremental) setTimeout(fitToView, 30);
      return;
    }

    // Layout groups if needed
    if (groupPosCache.size === 0) {
      layoutGroups(w, h);
    }

    computeVisible();
    render();

    if (!isIncremental) {
      setTimeout(fitToView, 30);
    }
  }

  // ===== Zoom / Pan =====
  function applyTransform() {
    graphRoot.setAttribute('transform', 'translate(' + transform.x + ',' + transform.y + ') scale(' + transform.scale + ')');
  }

  function zoom(delta: number, cx: number, cy: number) {
    const factor = delta > 0 ? 1.15 : 1 / 1.15;
    const ns = Math.max(0.05, Math.min(8, transform.scale * factor));
    const ratio = ns / transform.scale;
    transform.x = cx - (cx - transform.x) * ratio;
    transform.y = cy - (cy - transform.y) * ratio;
    transform.scale = ns;
    applyTransform();
  }

  function fitToView() {
    if (visNodes.length === 0) return;
    const rect = svg.getBoundingClientRect();
    const pad = 100;
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const n of visNodes) {
      var marginX, marginY;
      if (n.nodeType === 'group' || n.nodeType === 'groupExp') {
        marginX = GW; marginY = GH;
      } else if (n.nodeType === 'egoCenter') {
        marginX = EGO_CW / 2 + 10; marginY = egoCardHeight(!!n.title, true) / 2 + 10;
      } else if (n.nodeType === 'egoNeighbor' || n.nodeType === 'egoNeighborExp') {
        marginX = EGO_NW / 2 + 10; marginY = egoCardHeight(!!n.title, false) / 2 + 10;
      } else {
        marginX = ER + 30; marginY = ER + 30;
      }
      if (n.x - marginX < minX) minX = n.x - marginX;
      if (n.y - marginY < minY) minY = n.y - marginY;
      if (n.x + marginX > maxX) maxX = n.x + marginX;
      if (n.y + marginY > maxY) maxY = n.y + marginY;
    }
    const gw = maxX - minX;
    const gh = maxY - minY;
    const vw = rect.width - pad * 2;
    const vh = rect.height - pad * 2;
    if (gw <= 0 || gh <= 0) return;
    const scale = Math.min(vw / gw, vh / gh, 2);
    transform.scale = scale;
    transform.x = rect.width / 2 - ((minX + maxX) / 2) * scale;
    transform.y = rect.height / 2 - ((minY + maxY) / 2) * scale;
    applyTransform();
  }

  function scrollToNode(node: Point) {
    const rect = svg.getBoundingClientRect();
    transform.x = rect.width / 2 - node.x * transform.scale;
    transform.y = rect.height / 2 - node.y * transform.scale;
    applyTransform();
  }

  // A tooltip's lines, each shown on its own line; an empty one (no title) is left out.
  function showTooltip(x: number, y: number, lines: readonly (string | undefined)[]) {
    tooltip.textContent = lines.filter(Boolean).map(shown).join('\n');
    tooltip.style.left = (x + 14) + 'px';
    tooltip.style.top = (y - 32) + 'px';
    tooltip.classList.remove('hidden');
  }

  function hideTooltip() {
    tooltip.classList.add('hidden');
  }

  // ===== Global event handlers =====
  svg.addEventListener('wheel', function(e) {
    e.preventDefault();
    const r = svg.getBoundingClientRect();
    zoom(-e.deltaY, e.clientX - r.left, e.clientY - r.top);
  }, { passive: false });

  svg.addEventListener('mousedown', function(e) {
    if (e.button === 0 && !dragging) {
      panning = true;
      panStart = { x: e.clientX - transform.x, y: e.clientY - transform.y };
      svg.style.cursor = 'grabbing';
    }
  });

  // Click on background: deselect
  svg.addEventListener('click', function(e) {
    if (e.target === svg || e.target === graphRoot) {
      if (selectedEntityId !== null) {
        selectedEntityId = null;
        render();
      }
    }
  });

  document.addEventListener('mousemove', function(e) {
    if (panning) {
      transform.x = e.clientX - panStart.x;
      transform.y = e.clientY - panStart.y;
      applyTransform();
    }
    if (dragging) {
      const dx = (e.clientX - dragging.startX) / transform.scale;
      const dy = (e.clientY - dragging.startY) / transform.scale;
      if (Math.abs(dx) > 3 || Math.abs(dy) > 3) dragging.moved = true;
      const newX = dragging.origX + dx;
      const newY = dragging.origY + dy;
      dragging.node.x = newX;
      dragging.node.y = newY;

      // If dragging an ego node, update position cache
      if (egoCenter && egoPositions.has(dragging.node.id)) {
        egoPositions.set(dragging.node.id, { x: newX, y: newY });
      }

      // If dragging a group, update groupPosCache and move its child entities
      if (dragging.node.nodeType === 'group' || dragging.node.nodeType === 'groupExp') {
        groupPosCache.set(dragging.node.id, { x: newX, y: newY });
        // Move all children relative to group movement
        if (!dragging.childOffsets) {
          dragging.childOffsets = [];
          for (const vn of visNodes) {
            if (vn.kind === dragging.node.kind && (vn.nodeType === 'entity' || vn.nodeType === 'badge')) {
              dragging.childOffsets.push({
                node: vn,
                dx: vn.x - dragging.origX,
                dy: vn.y - dragging.origY,
              });
            }
          }
        }
        for (const child of dragging.childOffsets) {
          child.node.x = newX + child.dx;
          child.node.y = newY + child.dy;
        }
      }

      render();
    }
  });

  document.addEventListener('mouseup', function() {
    panning = false;
    dragging = null;
    svg.style.cursor = '';
  });

  document.addEventListener('keydown', function(e) {
    if (e.key === 'Escape') {
      selectedEntityId = null;
      hideTooltip();
      render();
    }
  });

  btnCollapse.addEventListener('click', collapseAll);
  btnZoomIn.addEventListener('click', function() {
    const r = svg.getBoundingClientRect();
    zoom(100, r.width / 2, r.height / 2);
  });
  btnZoomOut.addEventListener('click', function() {
    const r = svg.getBoundingClientRect();
    zoom(-100, r.width / 2, r.height / 2);
  });
  btnFit.addEventListener('click', fitToView);
  btnRefresh.addEventListener('click', function() {
    vscode.postMessage({ type: 'refresh' });
  });

  const resizeObs = new ResizeObserver(function() {
    // Only auto-fit on resize when in initial collapsed state
    if (visNodes.length > 0 && expandedKinds.size === 0) {
      fitToView();
    }
  });
  resizeObs.observe(svg);

  // ===== Message handling =====
  window.addEventListener('message', function(event) {
    const msg = event.data;
    switch (msg.type) {
      case 'graphData': {
        loadingEl.classList.add('hidden');
        emptyEl.classList.add('hidden');
        errorEl.classList.add('hidden');
        resolveColors(msg.colors);
        parseGraphData(msg.data, msg.degrees);
        egoCenter = null;
        egoExpanded.clear();
        egoPositions.clear();
        expandedKinds.clear();
        hiddenKinds.clear();
        forcedVisible.clear();
        selectedEntityId = null;
        showEntityEdges = true;
        groupPosCache.clear();
        buildFilterBar();
        // If a focus was requested before data loaded, apply it now
        if (pendingFocus && nodeMap.has(pendingFocus)) {
          const eid = pendingFocus;
          pendingFocus = null;
          enterEgoMode(eid);
        } else {
          pendingFocus = null;
          recompute(false);
        }
        break;
      }
      case 'loading': {
        loadingEl.classList.remove('hidden');
        emptyEl.classList.add('hidden');
        errorEl.classList.add('hidden');
        break;
      }
      case 'error': {
        loadingEl.classList.add('hidden');
        errorEl.classList.remove('hidden');
        errorMsg.textContent = shown(msg.message || 'Unknown error');
        break;
      }
      case 'focusEntity': {
        if (nodeMap.has(msg.entityId)) {
          enterEgoMode(msg.entityId);
        } else {
          pendingFocus = msg.entityId;
        }
        break;
      }
    }
  });
}
