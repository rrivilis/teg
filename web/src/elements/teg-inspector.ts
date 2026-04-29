/**
 * <teg-inspector> — right sidebar with three tabs: Inspector, Permissions, Log.
 *
 * Inspector tab: shows details for the selected node or region.
 * Permissions tab: lists available Interpreter moves for the selection.
 * Log tab: scrollable dialogue log (entries are clickable when they carry node/region IDs).
 *
 * Receives a `TegBridge` reference and a `selectedId`/`selectedKind` from
 * the parent <teg-app>. Fires "teg-request" (composed: true) when the user
 * clicks an Apply button in the Permissions tab. Fires "teg-highlight"
 * (composed: true) when the user clicks a log entry that has an associated
 * node or region ID.
 */

import { LitElement, html, css, nothing } from "lit";
import { customElement, property, state } from "lit/decorators.js";
import type { TegBridge } from "../wasm-bridge.js";
import type {
  RegionRecord,
  NodeRecord,
  LogEntry,
  PermissionRequest,
} from "../loro-schema.js";
import { TINCTURE_FILL, TINCTURE_STROKE, TINCTURE_LABEL } from "../canvas/tinctures.js";

@customElement("teg-inspector")
export class TegInspector extends LitElement {
  static styles = css`
    :host {
      display: flex;
      flex-direction: column;
      background: #242424;
      color: #ccc;
      font-family: monospace;
      font-size: 12px;
      min-width: 280px;
      border-left: 1px solid #444;
      overflow: hidden;
    }
    .tabs {
      display: flex;
      border-bottom: 1px solid #444;
    }
    .tab {
      flex: 1;
      padding: 6px;
      text-align: center;
      cursor: pointer;
      background: #2e2e2e;
      border-right: 1px solid #444;
      font-size: 11px;
      color: #aaa;
      user-select: none;
    }
    .tab:last-child { border-right: none; }
    .tab.active { background: #242424; color: #eee; border-bottom: 2px solid #88aaff; }
    .panel { flex: 1; overflow-y: auto; padding: 10px; }
    .row { display: flex; gap: 6px; margin-bottom: 5px; }
    .key  { color: #888; min-width: 100px; }
    .val  { color: #eee; word-break: break-all; }
    .swatch {
      display: inline-block;
      width: 14px; height: 14px;
      border-radius: 2px;
      vertical-align: middle;
      margin-right: 4px;
      border: 1px solid #555;
    }
    .action-btn {
      background: #333;
      color: #ccc;
      border: 1px solid #555;
      border-radius: 3px;
      padding: 3px 8px;
      cursor: pointer;
      font-size: 11px;
      margin-top: 4px;
      display: block;
      width: 100%;
      text-align: left;
    }
    .action-btn:hover { background: #444; }
    .log-entry {
      padding: 4px 0;
      border-bottom: 1px solid #333;
      font-size: 11px;
      line-height: 1.4;
    }
    .log-entry.clickable {
      cursor: pointer;
    }
    .log-entry.clickable:hover {
      background: #2a2a3a;
      border-radius: 3px;
    }
    .log-kind { color: #88aaff; }
    .log-denied { color: #ff6b6b; }
    .log-applied { color: #88cc88; }
    .section-title { color: #888; font-size: 10px; text-transform: uppercase; letter-spacing: 1px; margin: 8px 0 4px; }
    h4 { margin: 0 0 8px; color: #eee; font-size: 12px; }
  `;

  @property({ attribute: false }) bridge: TegBridge | null = null;
  @property() selectedId: string | null = null;
  @property() selectedKind: "node" | "region" | null = null;

  @state() activeTab: "inspector" | "permissions" | "log" = "inspector";

  render() {
    return html`
      <div class="tabs">
        ${(["inspector", "permissions", "log"] as const).map(t => html`
          <div
            class=${`tab ${this.activeTab === t ? "active" : ""}`}
            @click=${() => { this.activeTab = t; }}
          >${t.charAt(0).toUpperCase() + t.slice(1)}</div>
        `)}
      </div>
      <div class="panel">
        ${this.activeTab === "inspector"   ? this._renderInspector()   : nothing}
        ${this.activeTab === "permissions" ? this._renderPermissions() : nothing}
        ${this.activeTab === "log"         ? this._renderLog()         : nothing}
      </div>
    `;
  }

  // ── Inspector tab ──────────────────────────────────────────────────────────

  private _renderInspector() {
    if (!this.bridge) return html`<p>No engine loaded.</p>`;

    if (this.selectedKind === "node" && this.selectedId) {
      const node = this.bridge.node(this.selectedId);
      if (!node) return html`<p>Node not found.</p>`;
      return html`
        <h4>Node</h4>
        ${this._row("ID",       node.id.slice(-6))}
        ${this._row("Label",    node.label)}
        ${this._row("Kind",     node.kind)}
        ${this._tinctureRow(node.tincture)}
        ${this._row("Region",   node.region_id.slice(-6))}
      `;
    }

    if (this.selectedKind === "region" && this.selectedId) {
      const region = this.bridge.region(this.selectedId);
      if (!region) return html`<p>Region not found.</p>`;
      return html`
        <h4>Region</h4>
        ${this._row("ID",       region.id.slice(-6))}
        ${this._tinctureRow(region.tincture)}
        ${this._row("Class",    region.tincture_class)}
        ${this._row("Cut",      region.cut ?? "none (root)")}
        ${this._row("Depth",    String(region.nesting_depth))}
        ${this._row("Nodes",    String(region.node_ids.length))}
        ${this._row("Children", String(region.child_ids.length))}
      `;
    }

    // Nothing selected — show sheet summary.
    const meta = this.bridge.sheet();
    const regionIds = this.bridge.regionIds();
    const nodeIds   = this.bridge.nodeIds();
    const macroIds  = this.bridge.macroIds();
    return html`
      <h4>Phemic Sheet</h4>
      ${meta ? this._row("Mode", meta.mode) : nothing}
      ${this._row("Regions", String(regionIds.length))}
      ${this._row("Nodes",   String(nodeIds.length))}
      ${this._row("Macros",  String(macroIds.length))}
      ${macroIds.length > 0 ? html`
        <div class="section-title">Macros</div>
        ${macroIds.map(mid => {
          const m = this.bridge!.macro_(mid);
          if (!m) return nothing;
          return html`
            <div class="row">
              <span class="val">${m.name}</span>
              <span class="key">[${m.firing}]</span>
              <span class="key">${m.tincture}</span>
            </div>
          `;
        })}
      ` : nothing}
    `;
  }

  private _tinctureRow(t: string) {
    const fill   = (TINCTURE_FILL as Record<string, string>)[t]   ?? "#888";
    const stroke = (TINCTURE_STROKE as Record<string, string>)[t] ?? "#555";
    const label  = (TINCTURE_LABEL as Record<string, string>)[t]  ?? t;
    return html`
      <div class="row">
        <span class="key">Tincture</span>
        <span class="val">
          <span class="swatch" style="background:${fill};border-color:${stroke}"></span>
          ${label}
        </span>
      </div>
    `;
  }

  private _row(key: string, val: string) {
    return html`
      <div class="row">
        <span class="key">${key}</span>
        <span class="val">${val}</span>
      </div>
    `;
  }

  // ── Permissions tab ────────────────────────────────────────────────────────

  private _renderPermissions() {
    if (!this.bridge || !this.selectedId) {
      return html`<p style="color:#888">Select a node or region to see available permissions.</p>`;
    }

    const actions: Array<{ label: string; req: PermissionRequest }> = [];

    if (this.selectedKind === "node") {
      const node = this.bridge.node(this.selectedId);
      if (node) {
        actions.push({
          label: "Erase node",
          req: { kind: "erase", node_id: node.id, region_id: node.region_id },
        });
        // Iterate/de-iterate require a destination; show as placeholders.
        actions.push({
          label: "Iterate → (select target region first)",
          req: { kind: "iterate", node_id: node.id, src_region: node.region_id, dst_region: node.region_id },
        });
      }
    }

    if (this.selectedKind === "region") {
      const region = this.bridge.region(this.selectedId);
      if (region) {
        actions.push({
          label: "Add double-cut around region",
          req: { kind: "add_double_cut", region_id: region.id },
        });
        actions.push({
          label: "Remove double-cut",
          req: { kind: "remove_double_cut", region_id: region.id },
        });
        // Apply each manual macro.
        for (const mid of this.bridge.macroIds()) {
          const m = this.bridge.macro_(mid);
          if (m && m.firing === "manual") {
            actions.push({
              label: `Apply macro: ${m.name}`,
              req: { kind: "apply_macro", macro_id: m.id, region_id: region.id },
            });
          }
        }
      }
    }

    if (actions.length === 0) {
      return html`<p style="color:#888">No permissions available for this selection.</p>`;
    }

    return html`
      ${actions.map(a => html`
        <button class="action-btn" @click=${() => this._applyRequest(a.req)}>
          ${a.label}
        </button>
      `)}
    `;
  }

  private _applyRequest(req: PermissionRequest) {
    this.dispatchEvent(
      new CustomEvent<PermissionRequest>("teg-request", {
        detail:   req,
        bubbles:  true,
        composed: true,
      })
    );
  }

  // ── Log tab ────────────────────────────────────────────────────────────────

  private _renderLog() {
    if (!this.bridge) return html`<p>No engine loaded.</p>`;
    const entries = this.bridge.log();
    if (entries.length === 0) return html`<p style="color:#888">No log entries yet.</p>`;

    return html`${[...entries].reverse().map(e => this._renderLogEntry(e))}`;
  }

  private _renderLogEntry(e: LogEntry) {
    const cls = e.kind === "permission_denied" ? "log-denied"
              : e.kind === "permission_applied" ? "log-applied"
              : "";

    // Collect any IDs we can highlight from this entry.
    const highlightIds: string[] = [];
    if ((e as any).node_id)   highlightIds.push((e as any).node_id);
    if ((e as any).region_id) highlightIds.push((e as any).region_id);

    const isClickable = highlightIds.length > 0;

    if (isClickable) {
      return html`
        <div
          class=${`log-entry ${cls} clickable`}
          @click=${() => this._highlightFromLog(highlightIds)}
          title="Click to highlight in canvas"
        >
          <span class="log-kind">${e.kind}</span>
          ${this._logDetail(e)}
        </div>
      `;
    }

    return html`
      <div class=${`log-entry ${cls}`}>
        <span class="log-kind">${e.kind}</span>
        ${this._logDetail(e)}
      </div>
    `;
  }

  private _highlightFromLog(ids: string[]): void {
    this.dispatchEvent(
      new CustomEvent("teg-highlight", {
        detail:   { ids },
        bubbles:  true,
        composed: true,
      })
    );
  }

  private _logDetail(e: LogEntry): string {
    switch (e.kind) {
      case "inscription":        return ` → ${e.node_id.slice(-6)} in ${e.region_id.slice(-6)}`;
      case "region_added":       return ` → ${e.cut} ${e.tincture} (${e.region_id.slice(-6)})`;
      case "permission_applied": return ` ${e.permission} @ ${e.region_id.slice(-6)}`;
      case "permission_denied":  return ` ${e.permission}: ${e.reason}`;
      case "macro_fired":        return ` ${e.name} −${e.nodes_removed} +${e.nodes_inserted}`;
      case "fixpoint":           return ` (${e.auto_eliminations} auto, ${e.mixed_mode_double_cuts} mixed)`;
      case "observation":        return ` ${e.observation}`;
      case "inference_fired":    return ` ${e.rule_name}`;
      case "modal_affirmation":  return ` □ @ ${e.outer_region.slice(-6)}`;
      default:                   return "";
    }
  }
}

declare global {
  interface HTMLElementTagNameMap { "teg-inspector": TegInspector; }
}
