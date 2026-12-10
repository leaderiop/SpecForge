import * as vscode from "vscode";
import { shown } from "./display";
// The page's script: its function's source is written into the page. It is checked in the page's own program
// (tsconfig.webview.json, with the DOM), so the host program reads it by `require`, which it does not follow, and never
// sees the DOM; the bundle still holds it.
const { graphScript } = require("./graph-script") as { graphScript: (...page: never[]) => void };
import { fileUri } from "./paths";
import { isGraphAutoUpdate } from "./config";
import { graphChanged, sessionGraph } from "./lsp-client";
import { symbolColor } from "./symbols";

export class GraphWebviewPanel {
  private static instance: GraphWebviewPanel | undefined;

  private readonly panel: vscode.WebviewPanel;
  private readonly extensionUri: vscode.Uri;
  private disposables: vscode.Disposable[] = [];
  private isLoading = false;
  /** A rebuild reported while a load was out: the answer in flight may predate it. */
  private refreshAgain = false;

  private constructor(
    panel: vscode.WebviewPanel,
    extensionUri: vscode.Uri
  ) {
    this.panel = panel;
    this.extensionUri = extensionUri;

    this.panel.webview.html = this.getWebviewContent();

    this.panel.webview.onDidReceiveMessage(
      (message) => this.handleMessage(message),
      null,
      this.disposables
    );

    this.panel.onDidDispose(
      () => this.dispose(),
      null,
      this.disposables
    );

    // The language server tells the panel when it rebuilt (ADR 0268 D2), saved or not.
    this.disposables.push(
      graphChanged(() => {
        if (isGraphAutoUpdate()) {
          this.refresh();
        }
      })
    );

    this.refresh();
  }

  public static show(extensionUri: vscode.Uri): GraphWebviewPanel {
    if (GraphWebviewPanel.instance) {
      GraphWebviewPanel.instance.panel.reveal(vscode.ViewColumn.Beside);
      return GraphWebviewPanel.instance;
    }

    const panel = vscode.window.createWebviewPanel(
      "specforge.graphPanel",
      "SpecForge Graph",
      vscode.ViewColumn.Beside,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [
          vscode.Uri.joinPath(extensionUri, "media"),
        ],
      }
    );

    panel.iconPath = vscode.Uri.joinPath(
      extensionUri,
      "media",
      "specforge-icon.svg"
    );

    GraphWebviewPanel.instance = new GraphWebviewPanel(panel, extensionUri);
    return GraphWebviewPanel.instance;
  }

  public static getInstance(): GraphWebviewPanel | undefined {
    return GraphWebviewPanel.instance;
  }

  public focusEntity(entityId: string): void {
    this.panel.reveal(vscode.ViewColumn.Beside);
    this.panel.webview.postMessage({
      type: "focusEntity",
      entityId,
    });
  }

  public async refresh(): Promise<void> {
    if (this.isLoading) {
      this.refreshAgain = true;
      return;
    }
    this.isLoading = true;

    this.panel.webview.postMessage({ type: "loading" });

    try {
      const { graph, kinds, degrees } = await sessionGraph();
      const colors: Record<string, string> = {};
      for (const [kind, symbolKind] of Object.entries(kinds)) {
        colors[kind] = symbolColor(symbolKind);
      }
      this.panel.webview.postMessage({
        type: "graphData",
        data: graph,
        // The host's count of each entity's edges to other entities (Graph::degree).
        degrees,
        // Each kind's theme colour, from its declared symbol kind (ADR 0268 D4).
        colors,
      });
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      this.panel.webview.postMessage({
        type: "error",
        message,
      });
    } finally {
      this.isLoading = false;
      if (this.refreshAgain) {
        this.refreshAgain = false;
        void this.refresh();
      }
    }
  }

  private async handleMessage(message: {
    type: string;
    entityId?: string;
    file?: string;
    line?: number;
  }): Promise<void> {
    switch (message.type) {
      case "refresh": {
        await this.refresh();
        break;
      }
      case "openEntity": {
        if (message.file) {
          const uri = fileUri(message.file);
          const doc = await vscode.workspace.openTextDocument(uri);
          const editor = await vscode.window.showTextDocument(
            doc,
            vscode.ViewColumn.One
          );
          if (message.line && message.line > 0) {
            const position = new vscode.Position(message.line - 1, 0);
            editor.selection = new vscode.Selection(position, position);
            editor.revealRange(
              new vscode.Range(position, position),
              vscode.TextEditorRevealType.InCenter
            );
          }
        }
        break;
      }
    }
  }

  private getWebviewContent(): string {
    const cssUri = this.panel.webview.asWebviewUri(
      vscode.Uri.joinPath(this.extensionUri, "media", "graph-panel", "graph.css")
    );
    const nonce = getNonce();

    return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${this.panel.webview.cspSource} 'nonce-${nonce}'; script-src 'nonce-${nonce}';">
  <link rel="stylesheet" href="${cssUri}">
  <title>SpecForge Graph</title>
</head>
<body>
  <div id="toolbar">
    <div class="toolbar-group toolbar-buttons">
      <button id="btn-collapse-all" title="Collapse All">Collapse</button>
      <button id="btn-zoom-in" title="Zoom In">+</button>
      <button id="btn-zoom-out" title="Zoom Out">&minus;</button>
      <button id="btn-fit" title="Fit to View">Fit</button>
      <button id="btn-refresh" title="Refresh Graph">&#8635;</button>
    </div>
    <div id="node-count" class="toolbar-info"></div>
    <div id="loading-indicator" class="hidden">
      <span class="spinner"></span> Loading...
    </div>
  </div>
  <div id="filter-bar" class="hidden"></div>
  <div id="graph-container">
    <svg id="graph-svg" xmlns="http://www.w3.org/2000/svg">
      <defs>
        <marker id="arrowhead" markerWidth="10" markerHeight="7" refX="10" refY="3.5" orient="auto">
          <polygon points="0 0, 10 3.5, 0 7" fill="var(--vscode-editor-foreground)" opacity="0.6"/>
        </marker>
      </defs>
      <g id="graph-root">
        <g id="edges-group"></g>
        <g id="nodes-group"></g>
      </g>
    </svg>
    <div id="tooltip" class="hidden"></div>
    <div id="empty-state" class="hidden">
      <p>No graph data available.</p>
      <p>Run <code>specforge check</code> first, then reopen.</p>
    </div>
    <div id="error-state" class="hidden">
      <p id="error-message"></p>
    </div>
  </div>

  <script nonce="${nonce}">
    (${graphScript.toString()})(acquireVsCodeApi(), ${shown.toString()});
  </script>
</body>
</html>`;
  }

  private dispose(): void {
    GraphWebviewPanel.instance = undefined;

    for (const d of this.disposables) {
      d.dispose();
    }
    this.disposables = [];
  }
}

function getNonce(): string {
  let text = "";
  const possible =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
  for (let i = 0; i < 32; i++) {
    text += possible.charAt(Math.floor(Math.random() * possible.length));
  }
  return text;
}
