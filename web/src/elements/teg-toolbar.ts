/**
 * <teg-toolbar> — top panel: Reload, Fixpoint, Source toggle, Open file.
 *
 * Fires custom events (composed: true) upward to <teg-app>:
 *   "teg-reload"        — user wants to reload (with optional { source } detail)
 *   "teg-fixpoint"      — user clicked Run Fixpoint
 *   "teg-toggle-source" — user clicked the Source editor toggle
 */

import { LitElement, html, css } from "lit";
import { customElement, property, state } from "lit/decorators.js";
import type { TegBridge } from "../wasm-bridge.js";

@customElement("teg-toolbar")
export class TegToolbar extends LitElement {
  static styles = css`
    :host {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 6px 12px;
      background: #2a2a2a;
      border-bottom: 1px solid #444;
      color: #ddd;
      font-family: system-ui, sans-serif;
      font-size: 13px;
      min-height: 40px;
    }
    button {
      background: #3a3a3a;
      color: #ddd;
      border: 1px solid #555;
      border-radius: 4px;
      padding: 4px 12px;
      cursor: pointer;
      font-size: 12px;
    }
    button:hover  { background: #4a4a4a; }
    button:active { background: #222; }
    .error {
      color: #ff6b6b;
      font-size: 11px;
      flex: 1;
    }
    .spacer { flex: 1; }
    select {
      background: #3a3a3a;
      color: #ddd;
      border: 1px solid #555;
      border-radius: 4px;
      padding: 4px 8px;
      font-size: 12px;
    }
    .file-btn {
      background: #3a3a3a;
      color: #ddd;
      border: 1px solid #555;
      border-radius: 4px;
      padding: 4px 12px;
      cursor: pointer;
      font-size: 12px;
      display: inline-flex;
      align-items: center;
      user-select: none;
    }
    .file-btn:hover  { background: #4a4a4a; }
    .file-btn:active { background: #222; }
  `;

  @property({ attribute: false }) bridge: TegBridge | null = null;
  @state() errorMsg = "";
  @state() fixpointRunning = false;

  render() {
    return html`
      <button @click=${this._reload}>&#9679; Reload</button>
      <button
        @click=${this._fixpoint}
        ?disabled=${this.fixpointRunning || !this.bridge}
      >&#9654; Fixpoint</button>
      <button @click=${this._toggleSource} title="Edit .teg source">&#9000; Source</button>
      <label class="file-btn" title="Open .teg file">
        &#128194; Open
        <input
          type="file"
          accept=".teg"
          style="display:none"
          @change=${this._openFile}
        >
      </label>
      <span class="spacer"></span>
      ${this.errorMsg
        ? html`<span class="error">Error: ${this.errorMsg}</span>`
        : ""}
    `;
  }

  private _reload() {
    this.dispatchEvent(
      new CustomEvent("teg-reload", { bubbles: true, composed: true })
    );
  }

  private async _fixpoint() {
    if (!this.bridge) return;
    this.fixpointRunning = true;
    try {
      this.bridge.runFixpoint();
    } catch (e) {
      this.errorMsg = String(e);
    } finally {
      this.fixpointRunning = false;
    }
  }

  private _toggleSource() {
    this.dispatchEvent(
      new CustomEvent("teg-toggle-source", { bubbles: true, composed: true })
    );
  }

  private _openFile(e: Event) {
    const input = e.target as HTMLInputElement;
    const file  = input.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const text = reader.result as string;
      this.dispatchEvent(
        new CustomEvent("teg-reload", {
          detail:   { source: text },
          bubbles:  true,
          composed: true,
        })
      );
    };
    reader.readAsText(file);
    // Reset the input so the same file can be re-opened.
    input.value = "";
  }

  setError(msg: string) { this.errorMsg = msg; }
  clearError()          { this.errorMsg = ""; }
}

declare global {
  interface HTMLElementTagNameMap { "teg-toolbar": TegToolbar; }
}
