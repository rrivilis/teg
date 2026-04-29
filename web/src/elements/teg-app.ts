/**
 * <teg-app> — root shell element.
 *
 * Layout:
 *   ┌──────────────────────────────────────┐
 *   │  <teg-toolbar>                        │  top panel
 *   ├──────────────────────────────────────┤
 *   │  [source editor — shown when open]   │  collapsible
 *   ├────────────────────────┬─────────────┤
 *   │  SVG canvas (light DOM)│ <teg-       │
 *   │  TegCanvas instance    │  inspector> │
 *   └────────────────────────┴─────────────┘
 *
 * Responsibilities:
 *   - Load / reload the WASM engine via TegBridge.
 *   - Own the TegCanvas and TegBridge instances.
 *   - Route "teg-reload", "teg-fixpoint", "teg-request", "teg-select" events.
 *   - Re-render the SVG canvas on every "teg-update" event.
 *   - Pass bridge + selection state down to <teg-inspector>.
 */

import { LitElement, html, css, nothing } from "lit";
import { customElement, state, query } from "lit/decorators.js";

import { TegBridge, type TegUpdatePayload } from "../wasm-bridge.js";
import { TegCanvas } from "../canvas/canvas.js";
import type { PermissionRequest } from "../loro-schema.js";

// Side-effect imports — register custom elements.
import "./teg-toolbar.js";
import "./teg-inspector.js";

// Default source shown when no file is loaded.
// Roberts Fig. 2 — "It is not possible that a man falls in business without trying"
const DEFAULT_SOURCE = `sheet assertion {
  verso_cut {
    region modal : azure {
      man x
      falls_in_business x
      recto_cut { tries x }
    }
  }
}
`;

@customElement("teg-app")
export class TegApp extends LitElement {
  static styles = css`
    :host {
      display: flex;
      flex-direction: column;
      width: 100%;
      height: 100%;
      background: #1a1a1a;
      overflow: hidden;
    }
    .body {
      display: flex;
      flex: 1;
      overflow: hidden;
    }
    .canvas-host {
      flex: 1;
      position: relative;
      overflow: hidden;
    }
    teg-inspector {
      width: 300px;
      flex-shrink: 0;
    }
    .status-bar {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 3px 12px;
      background: #1e1e1e;
      border-top: 1px solid #333;
      font-family: monospace;
      font-size: 11px;
      color: #888;
      min-height: 24px;
    }
    .status-ok  { color: #88cc88; }
    .status-err { color: #ff6b6b; }
    .loading-overlay {
      position: absolute;
      inset: 0;
      display: flex;
      align-items: center;
      justify-content: center;
      background: rgba(26,26,26,0.8);
      color: #aaa;
      font-family: monospace;
      font-size: 14px;
    }
    .source-editor {
      display: flex;
      flex-direction: column;
      background: #1a1a1a;
      border-bottom: 1px solid #444;
      height: 180px;
      flex-shrink: 0;
    }
    .source-editor textarea {
      flex: 1;
      background: #1a1a1a;
      color: #ccc;
      border: none;
      padding: 10px;
      font-family: monospace;
      font-size: 12px;
      resize: none;
      outline: none;
    }
    .source-editor-row {
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 4px 8px;
      border-top: 1px solid #333;
      background: #222;
    }
    .source-editor-row button {
      background: #3a3a3a;
      color: #ddd;
      border: 1px solid #555;
      border-radius: 4px;
      padding: 3px 10px;
      cursor: pointer;
      font-size: 12px;
    }
    .source-editor-row button:hover { background: #4a4a4a; }
    .source-editor-hint {
      font-family: monospace;
      font-size: 11px;
      color: #666;
    }
  `;

  @state() bridge: TegBridge | null = null;
  @state() loadError: string | null = null;
  @state() loading = true;
  @state() selectedId: string | null = null;
  @state() selectedKind: "node" | "region" | null = null;
  @state() logLen = 0;
  @state() showSource = false;
  @state() sourceText = DEFAULT_SOURCE;

  @query(".canvas-host") canvasHost!: HTMLDivElement;
  private canvas: TegCanvas | null = null;

  override connectedCallback() {
    super.connectedCallback();
    // Listen for teg-update from wasm-bridge (bubbles up through window).
    window.addEventListener("teg-update", this._onTegUpdate);
    // Listen for teg-select from canvas SVG (bubbles up through DOM).
    this.addEventListener("teg-select",        this._onTegSelect   as EventListener);
    // Route inspector permission requests.
    this.addEventListener("teg-request",       this._onTegRequest  as EventListener);
    // Route toolbar actions.
    this.addEventListener("teg-reload",        this._onReload      as EventListener);
    // Highlight nodes from log entries.
    this.addEventListener("teg-highlight",     this._onTegHighlight as EventListener);
    // Edge connect from canvas.
    this.addEventListener("teg-connect",       this._onTegConnect  as EventListener);
    // Source panel toggle from toolbar.
    this.addEventListener("teg-toggle-source", this._onToggleSource as EventListener);
  }

  override disconnectedCallback() {
    super.disconnectedCallback();
    window.removeEventListener("teg-update", this._onTegUpdate);
  }

  override async firstUpdated() {
    // Create the canvas into the host div (light DOM — not shadow DOM).
    this.canvas = new TegCanvas(this.canvasHost);
    await this._load(DEFAULT_SOURCE);
  }

  render() {
    return html`
      <teg-toolbar .bridge=${this.bridge}></teg-toolbar>
      ${this.showSource ? html`
        <div class="source-editor">
          <textarea
            .value=${this.sourceText}
            @input=${(e: InputEvent) => { this.sourceText = (e.target as HTMLTextAreaElement).value; }}
            spellcheck="false"
          ></textarea>
          <div class="source-editor-row">
            <button @click=${() => this._load(this.sourceText)}>&#9654; Run</button>
            <span class="source-editor-hint">Enter/edit TEG source, then click Run</span>
          </div>
        </div>
      ` : nothing}
      <div class="body">
        <div
          class="canvas-host"
          @dragover=${(e: DragEvent) => e.preventDefault()}
          @drop=${this._onFileDrop}
        >
          ${this.loading ? html`
            <div class="loading-overlay">Loading TEG-Lang engine…</div>
          ` : nothing}
        </div>
        <teg-inspector
          .bridge=${this.bridge}
          .selectedId=${this.selectedId}
          .selectedKind=${this.selectedKind}
        ></teg-inspector>
      </div>
      <div class="status-bar">
        ${this.loadError
          ? html`<span class="status-err">${this.loadError}</span>`
          : html`
            <span class="status-ok">&#9679; ready</span>
            <span>${this.bridge?.regionIds().length ?? 0} regions</span>
            <span>${this.bridge?.nodeIds().length ?? 0} nodes</span>
            <span>${this.logLen} log entries</span>
          `}
      </div>
    `;
  }

  // ── Engine loading ──────────────────────────────────────────────────────────

  private async _load(source: string) {
    this.loading   = true;
    this.loadError = null;
    try {
      if (this.bridge) {
        await this.bridge.reload(source);
      } else {
        this.bridge = await TegBridge.create(source);
      }
      if (this.bridge) {
        this.canvas?.connect(this.bridge);
        // Flash all nodes briefly on load to signal successful parse.
        const nodeIds = this.bridge.nodeIds();
        if (nodeIds.length > 0) {
          this.canvas?.flashNodes(nodeIds);
        }
      }
      this.loadError = null;
    } catch (e) {
      console.error("[teg-app] load failed:", e);
      this.loadError = String(e);
    } finally {
      this.loading = false;
      this.requestUpdate();
    }
  }

  // ── Event handlers ──────────────────────────────────────────────────────────

  private _onTegUpdate = (e: Event) => {
    const ev = e as CustomEvent<TegUpdatePayload>;
    this.logLen = ev.detail.snapshot.log.length;

    // Flash any newly added nodes.
    if (this.bridge) {
      const currentIds = new Set(this.bridge.nodeIds());
      const prevIds = (this as any)._prevNodeIds as Set<string> | undefined;
      if (prevIds) {
        const newIds = [...currentIds].filter(id => !prevIds.has(id));
        if (newIds.length > 0) {
          this.canvas?.flashNodes(newIds);
        }
      }
      (this as any)._prevNodeIds = currentIds;
    }

    this.canvas?.render();
    // Force Lit to re-render the status bar / inspector.
    this.requestUpdate();
  };

  private _onTegSelect = (e: CustomEvent<{ kind: string; id: string }>) => {
    this.selectedId   = e.detail.id;
    this.selectedKind = e.detail.kind as "node" | "region";
  };

  private _onTegRequest = (e: CustomEvent<PermissionRequest>) => {
    this.bridge?.applyRequest(e.detail);
  };

  private _onReload = (e: CustomEvent) => {
    this._load(e.detail?.source ?? this.sourceText);
  };

  private _onTegHighlight = (e: CustomEvent<{ ids: string[] }>) => {
    this.canvas?.setHighlight(e.detail.ids);
    setTimeout(() => this.canvas?.clearHighlight(), 2000);
  };

  private _onTegConnect = (e: CustomEvent<{ src: string; tgt: string }>) => {
    // Full edge insertion is Phase 10. Log for now.
    console.log("[teg-app] teg-connect:", e.detail);
  };

  private _onToggleSource = () => {
    this.showSource = !this.showSource;
  };

  private _onFileDrop = async (e: DragEvent) => {
    e.preventDefault();
    const file = e.dataTransfer?.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      this.sourceText = text;
      await this._load(text);
    } catch (err) {
      console.error("[teg-app] file drop failed:", err);
      this.loadError = String(err);
    }
  };
}

declare global {
  interface HTMLElementTagNameMap { "teg-app": TegApp; }
}
