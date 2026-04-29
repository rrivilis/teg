# TEG-Lang

**A programming environment where position is type, and evaluation is graph rewriting you can watch.**
**Programs are graphs you can draw on a blackboard and watch how they evaluate.**

In most languages, every term carries its modal status as an annotation: `Possible<Bird>`, `Necessary<Consequence>`, `@Command`, `Option<T>`. This works fine in isolation. It starts to break down when you need to reason *across* modes simultaneously — actual facts checked against commanded rules, epistemic uncertainty coexisting with logical necessity, possible states constrained by necessary conditions — because the annotation bookkeeping begins to overwhelm the reasoning itself.

TEG-Lang takes a different approach: **remove the annotations entirely**. The surface of the program is divided into *regions*, each carrying a visual pattern (its *tincture*) that specifies the ontological mode of everything inscribed in it. A node placed in a blue-lined region is a logical possibility. The same node moved to the plain white region is an actual fact. The type is the placement.

Evaluation is graph rewriting. The engine applies licensed transformations to the shared graph and you watch the structure change. The result is not a return value — it is the final state of the graph, together with the full history of every move that produced it.

---

## What it's useful for

TEG-Lang fits naturally wherever things exist in different *modes* and the relations between those modes matter.

### Policy and compliance reasoning

Actual facts, possible interpretations, and commanded rules all live in different regions. Fur-class macros (deontic/necessary) fire automatically at fixpoint, producing their consequences unconditionally:

```teg
sheet assertion {
    // Actual state — the white default region
    employee alice
    role alice engineer

    // A commanded rule: engineers need approval (auto-fires)
    macro require_approval : vair {
        role $x engineer
        =>
        needs_approval $x
    }
}
```

Run to fixpoint: `needs_approval alice` is inscribed as a necessary consequence. No conditional logic, no runtime dispatch — the rule fires because its region is `vair` (commanded).

### Workflow and state-stage modeling

Stages of a document or work item live in different regions. Moving a node across a region boundary *is* the transition — there is no separate status field to maintain. An ermine (logically necessary) macro auto-promotes items when their pattern matches:

```teg
sheet assertion {
    // A proposal in the epistemic region — asserted but not yet established
    region r : sable {
        draft_proposal
    }

    // Necessary rule: once draft_proposal matches, it becomes final
    macro finalize : ermine {
        draft_proposal
        =>
        final_proposal
    }
}
```

### Mixed-modal argument and knowledge graphs

When mapping an argument where some claims are established facts, some are epistemic defaults ("not known to be false"), and some are necessary conclusions, each claim lives in the appropriate region. The graph makes the modal structure of the argument legible at a glance:

```teg
sheet assertion {
    bird tweety                     // actual fact (argent)

    region epistemic : sable {
        can_fly tweety              // default — could be defeated
    }
}
```

Adding a `recto_cut` inside `epistemic` around an edge to a new region introduces the defeat condition without touching the original fact.

### Strict conditional and modal reasoning

The canonical case: "Necessarily, if a man falls in business, he tries" — encoded as a verso cut (modal negation) containing a recto cut (factual negation):

```teg
sheet assertion {
    verso_cut : azure {
        man x
        falls_in_business x
        recto_cut {
            tries x
        }
    }
}
// "It is not possible that a man falls in business without trying"
// i.e., necessarily: falling in business → tries
```

### Visual rule systems

Macros are inscribed on the sheet as first-class graph elements, not external code. A Fur-class macro fires unconditionally (necessary). A Color-class macro requires explicit request (possible). A Metal-class macro fires once (actual-world fact). You can build rule engines, normalizers, or graph transformers entirely within the language:

```teg
sheet assertion {
    macro normalize : ermine {   // ermine = logically necessary
        draft
        =>
        final
    }

    draft       // becomes "final" automatically on fixpoint
}
```

---

## Quick start

### Web editor (recommended)

The primary interface is a browser-based interactive editor built on WASM + Lit + Loro CRDT. No native dependencies, runs entirely in the browser.

```bash
# One-time: build the WASM package from the Rust engine
cd web
npm install
npm run wasm     # → web/wasm-pkg/

# Start the dev server
npm run dev      # → http://localhost:5173
```

The editor opens with Roberts Fig. 2 loaded by default. You will see:

- **Canvas** — the Phemic sheet rendered as SVG with heraldic tincture patterns, solid/dashed cut ellipses, node circles with labels, and identity lines. Click a node or region to select it; drag to reposition. Double-click a node to rename it inline. Right-click (or click the context chevron) to erase, rename, or add/remove a double cut.
- **Inspector panel** — three tabs:
  - *Inspector*: details for the selected node or region (ID, label, kind, tincture with swatch, region membership)
  - *Permissions*: available Interpreter moves for the current selection (Erase, Add/Remove double-cut, Apply macro)
  - *Log*: scrollable dialogue history; click any log entry to highlight the corresponding node or region on the canvas
- **Toolbar** — Reload (re-parses the default source), Fixpoint (runs the engine to fixpoint), Source (toggle the inline `.teg` source editor), and Open (load a `.teg` file from disk)
- **Source editor** — edit `.teg` programs directly in the browser; press ▶ Run to load your changes
- **File drag-and-drop** — drag a `.teg` file onto the canvas to load it
- **Status bar** — live region count, node count, and log entry count

### Native viewer

```bash
# Run one of the included examples
cargo run --bin teg-run -- examples/fig2.teg
cargo run --bin teg-run -- examples/fig6.teg
cargo run --bin teg-run -- examples/macros.teg

# Run your own program
cargo run --bin teg-run -- myprogram.teg
```

The native viewer opens a desktop window (egui) showing the sheet with tincture patterns, cut boundaries, nodes, edges, cross-region reference edges, and any active macros.

---

## How it works

### Position is type

In a conventional language you write:

```
x : Int
f : A -> B
```

The type travels with the term. In TEG-Lang, terms carry no type annotation. *Where you place a term on the sheet determines what kind of thing it is*:

| Region tincture | What nodes inscribed there refer to |
|---|---|
| `argent` (white) | An existing individual in the actual world |
| `azure` (blue lines) | Something in the domain of logical possibility |
| `gules` (red lines) | Something that is metaphysically possible |
| `sable` (crosshatch) | Something not known to be false (epistemic) |
| `vair` (arch pattern) | Something commanded — deontic necessity |
| `ermine` (spots) | Something rationally/logically necessary |

Move a node from one region to another and you have changed its ontological status — not by casting or coercion, but because the surface now speaks differently.

### The Phemic sheet

The **Phemic sheet** is the total computational surface. Everything you write is inscribed on it. Its outermost border carries a *tincture* that determines the **illocutionary force** of the whole program:

| Declaration | Meaning |
|---|---|
| `sheet assertion { }` | Sheet of Assertion — scribing a graph asserts it as true |
| `sheet question { }` | Sheet of Interrogation — scribing a graph poses it as an open question |
| `sheet command { }` | Sheet of Destination — scribing a graph commits to it as a goal |

The same internal graph on different sheets has categorically different meaning — not different truth values, but different *speech acts*.

### The dialogue model

Computation is not term reduction. It is a structured dialogue:

1. **Graphist** inscribes the initial graph — nodes in regions, cuts, edges, macro definitions.
2. **Interpreter** applies licensed inference permissions — the "evaluation step". Every proposed transformation is validated. Applied moves are logged; denied moves are also logged (no silent failures).
3. The session reaches **fixpoint** when no further automatic simplifications are possible: no cancellable double cuts, no firing Fur macros, no pending rules.

The output is not a value — it is the **transformed graph** in its final state, rendered as a visual artifact with the full history of how it got there.

---

## Syntax reference

### Sheet declaration

Every TEG-Lang program is a single sheet:

```teg
sheet assertion {
    // ... graph contents ...
}
```

### Nodes

A bare identifier inscribes a **value node** — an individual (or line of identity in Peirce's sense):

```teg
sheet assertion {
    socrates        // value node named "socrates"
    plato           // another value node
}
```

A `predicate variable` pair inscribes a **predicate node** applied to a variable. The variable is a line of identity — if the same name appears again in the same region, it refers to the same individual:

```teg
sheet assertion {
    man x               // predicate "man" applied to individual x
    mortal x            // predicate "mortal" applied to the SAME x
    // Together: man(x) ∧ mortal(x) — there is an x who is both man and mortal
}
```

### Regions and tinctures

Named regions declare a sub-domain of the sheet with its own tincture. A `region` declaration is sugar for a *verso cut* (see below) with an explicit tincture:

```teg
sheet assertion {
    region poss : azure {
        will_rain       // will_rain lives in the logical-possibility domain
    }
}
// Reads: "It is logically possible that it will rain"
```

Available tinctures (full list):

| Keyword | Class | Semantic domain |
|---|---|---|
| `argent` | Metal | Actuality (default — blank sheet) |
| `or` | Metal | Actual in a special/indexed sense |
| `azure` | Color | Logical possibility |
| `sable` | Color | Epistemic possibility (not known false) |
| `gules` | Color | Metaphysical (objective) possibility |
| `purpure` | Color | Ability — agent-relative possibility |
| `vert` | Color | Interrogative — under investigation |
| `vair` | Fur | Commanded — deontic necessity |
| `potent` | Fur | Compelled — causal/physical necessity |
| `ermine` | Fur | Rationally necessitated — logical necessity |

### Cuts

A **cut** is a closed boundary drawn on the sheet. It is the single unifying primitive for negation, modal shift, and scope introduction. There are exactly two kinds, distinguished by what happens to the excised surface:

#### Verso cut — modal negation

```teg
verso_cut : azure {
    will_rain
}
// Reads: "It is NOT possible (in the logical sense) that it will rain"
// The interior surface is overturned (verso), exposing the modal domain.
```

`verso_cut` without an explicit tincture inherits the tincture of the enclosing region.

#### Recto cut — factual negation

```teg
recto_cut {
    it_is_raining
}
// Reads: "It is NOT the case that it is raining"
// The interior surface is left undisturbed.
```

#### Nesting

Cuts nest freely. The classic Peircean conditional (strict implication) requires a verso cut containing a recto cut:

```teg
sheet assertion {
    verso_cut : azure {
        man x
        falls_in_business x
        recto_cut {
            tries x
        }
    }
}
// Roberts Fig. 2:
// "It is not possible that a man falls in business without trying"
// i.e., necessarily: if man falls in business, then he tries
```

**Cut parity** determines what inference rules (permissions) are licensed:
- Even enclosure (0, 2, 4, … cuts deep) — Erasure is licensed
- Odd enclosure (1, 3, 5, … cuts deep) — Insertion is licensed

### Edges

#### Intra-region: identity line

Asserts that two nodes are the same individual:

```teg
sheet assertion {
    a -- b      // a and b are the same individual
}
```

#### Intra-region: dependency

Asserts that one node's existence or value depends on another's:

```teg
sheet assertion {
    cause -> effect
}
```

#### Cross-region: reference edge

Relates individuals of *different ontological categories* — a node in one tincture region to a node in another. This is a primitive relation, not a coercion:

```teg
sheet assertion {
    region actual : argent {
        bird x
    }
    region possible : azure {
        can_fly y
    }
    x -ref-> y      // x (an actual bird) references y (a possible flyer)
}
```

The tincture hierarchy governs which crossings are valid:

```
Metal (actuality) → Color (possibility) → Fur (necessity)
```

- `Metal → Color` — valid: an actual individual instantiates or lacks a possibility
- `Color → Fur` — valid: a possible state is compelled or commanded
- `Metal → Fur` — requires explicit annotation (skips the modal layer)
- Any downward crossing — invalid (a necessity cannot reference a mere actuality)

### Macros

A **macro** is a rewrite rule inscribed on the sheet itself — not external code, but a first-class graph element. Wherever the LHS pattern matches a subgraph, the RHS pattern replaces it.

```teg
macro <name> : <tincture> {
    <lhs pattern>
    =>
    <rhs pattern>
}
```

**Pattern syntax:**
- `$x` — a wildcard variable: matches any node and binds it to `x`
- `foo` — a literal: matches only a node with label `foo`
- `pred $x` — matches a predicate node `pred` connected to any variable `x`
- `$x -- $y` — an identity edge between two pattern variables
- `$x -> $y` — a dependency edge between two pattern variables

**Tincture governs when the macro fires:**

| Macro tincture class | Firing behaviour |
|---|---|
| Fur (`vair`, `potent`, `ermine`) | **Auto-fires** on every fixpoint pass — a necessary rule |
| Color (`azure`, `sable`, `gules`, etc.) | **Manual** — requires explicit `ApplyMacro` request |
| Metal (`argent`, `or`) | **Once** — fires once on first match, then stops |

**Variable sharing between LHS and RHS:**

A variable `$x` that appears in both the LHS and RHS is **preserved**: the matched node stays in the region unchanged (keeps its ID). Variables only in the LHS are removed; variables only in the RHS are inserted fresh.

```teg
// Necessary rename: "provisional" → "established" (auto-fires)
macro promote : ermine {
    provisional
    =>
    established
}

// Identity macro: $x → $x (preserves the node, does nothing)
macro identity : azure {
    $x
    =>
    $x
}

// Edge addition: connect $x to a new "processed" node (preserves $x)
macro mark_processed : vair {
    $x
    =>
    $x -> processed
}
```

**Example — three macros across all tincture classes:**

```teg
sheet assertion {
    // Fur: auto-fires — "provisional" becomes "established" automatically
    macro provisionally_established : ermine {
        provisional
        =>
        established
    }

    // Color: manual — annotate any node as "possible" on request
    macro annotate_possible : azure {
        $x
        =>
        possible $x
    }

    // Metal: fires once — rename a specific actual node
    macro rename_actual : argent {
        old_name
        =>
        new_name
    }

    provisional          // will be auto-renamed by the ermine macro
    old_name             // will be renamed by the argent macro on first fixpoint pass
}
```

### Comments

```teg
// This is a line comment
```

---

## Inference permissions

The **Interpreter** role may apply four licensed transformations to the shared sheet. These are the graphical analogs of Peirce's four rules of inference for Existential Graphs:

| Permission | Rule | Condition |
|---|---|---|
| **Erasure** | Remove any graph | Must be in an evenly-enclosed area |
| **Insertion** | Add any graph | Must be in an oddly-enclosed area |
| **Iteration** | Copy a graph deeper | Target must be more deeply nested |
| **De-iteration** | Remove a copy | A shallower copy must already exist |
| **Double-cut addition** | Wrap graph in two nested cuts of the same mode | Always licensed |
| **Double-cut removal** | Remove two nested same-mode cuts with nothing between | Cuts must match mode and be empty between them |
| **Macro application** | Apply a named macro rule to a region | Macro must exist; LHS must match in the region |

The engine runs double-cut elimination and Fur-class macros to **fixpoint** automatically. Other permissions require explicit Interpreter requests via the API.

### Mixed-mode double cuts

A `verso_cut` immediately containing a `recto_cut` (or vice versa) does **not** cancel — it produces a **modal affirmation**:

- `verso_cut { recto_cut { G } }` ≡ `◇_t(¬G)` — it is possible that not-G
- `recto_cut { verso_cut { G } }` ≡ `□_t(G)` — necessarily G

These are semantically meaningful configurations and are flagged in the dialogue log as observations. The `ModalAffirmation` permission makes the □_t reading explicit by replacing the structure with a single `Modal` node.

---

## Examples

### Fig. 6 — Simple possibility

```teg
// "It is possible that it will rain"
sheet assertion {
    region r : azure {
        will_rain
    }
}
```

### Fig. 2 — Strict implication

```teg
// "It is not possible that a man falls in business without trying"
// Equivalent to: necessarily, if a man falls in business, he tries
sheet assertion {
    verso_cut : azure {
        man x
        falls_in_business x
        recto_cut {
            tries x
        }
    }
}
```

### Sheet of Interrogation

```teg
// "Is it possible that it will rain?"
sheet question {
    region r : azure {
        will_rain
    }
}
```

### Cross-region reference

```teg
// An actual bird x is referenced to a possible flyer y
sheet assertion {
    region actual : argent {
        bird x
    }
    region possible : azure {
        can_fly y
    }
    x -ref-> y
}
```

### Nested tinctures

```teg
// "It is not logically possible that there is a commanded state where x obtains
//  without x being rationally necessary"
sheet assertion {
    verso_cut : azure {
        region deontic : vair {
            obtains x
            recto_cut {
                region nec : ermine {
                    necessary x
                }
            }
        }
    }
}
```

### Macros as first-class rules

```teg
// See examples/macros.teg for a full demonstration.
// Fur-class macros auto-fire; Color and Metal macros require explicit requests.
sheet assertion {
    macro normalize : ermine {
        draft
        =>
        final
    }

    draft       // will automatically become "final" on fixpoint run
}
```

---

## Architecture overview

### Rust crates

```
teg-lang/src/
  core/
    tincture.rs   — 10 tinctures, Metal/Color/Fur class hierarchy, crossing validity
    cut.rs        — CutMode (Verso/Recto), double-cut cancellation rule
    sheet.rs      — Node, Edge, Region, PhemicSheet (+ macros: Vec<MacroDef>)
    pattern.rs    — MacroId, PatternAtom, PatternNode, SubgraphPattern, MacroDef
    graph.rs      — Traversal utilities (parity, stratum ordering, ref-edge queries)
  dialogue/
    permissions.rs — Four inference permissions + macro application
    log.rs         — Append-only dialogue log (Graphist inscriptions + Interpreter moves
                     + MacroInscribed + MacroFired entries)
    engine.rs      — PropagationEngine: Graphist API + Interpreter API + fixpoint runner
                     (Fur macros auto-fire; manual queue handles Color/Metal macros)
    macro_match.rs — Backtracking subgraph pattern matcher + macro application
    inference.rs   — InferenceRule trait
    rules/         — IterationBridgeRule, ModalDerivationRule
  parser/
    lexer.rs      — Tokenizer (+ Token::Macro, Token::FatArrow, Token::PatternVar)
    ast.rs        — AST types (SheetDecl, Stmt, PatternNodeRef, PatternStmt)
    parser.rs     — Recursive descent parser (+ macro declarations)
    lower.rs      — Lowering pass: AST → PropagationEngine (+ pattern lowering)
    mod.rs        — Public parse() entry point
  render/             [feature = "native-viewer"]
    layout.rs     — LayoutStore: NodeId/RegionId → screen coordinates
    tinctures.rs  — Heraldic fill patterns (10 tinctures)
    cuts.rs       — Cut boundary rendering (solid oval / dotted oval)
    edges.rs      — Node shapes and edge lines
    sheet.rs      — Top-level render_sheet + macro overlay panel
    editor.rs     — Interactive editor (drag, selection, sidebar, status bar)
  semantics/
    frame.rs      — AccessibilityFrame (Kripke worlds + accessibility relations)
    model.rs      — SemanticModel: evaluate ⟦·⟧_t per tincture
    modal_affirmation.rs — ModalAffirmation permission implementation
  wasm_schema.rs  — SheetSnapshot + all Record types; the Loro document wire format
  bin/
    viewer.rs     — Standalone viewer (hardcoded Roberts Fig. 2 as default)
    teg-run.rs    — CLI: run any .teg file

teg-wasm/src/
  lib.rs          — WasmEngine (wasm-bindgen): from_source, snapshot, run_fixpoint,
                    apply_request, auto_layout; pure-Rust layout algorithm (no egui)
```

### Web editor stack

```
web/
  src/
    loro-schema.ts     — TypeScript types for the Loro document schema (the wire format
                         design artifact: RegionRecord, NodeRecord, LogEntry, etc.)
    wasm-bridge.ts     — TegBridge: loads WASM, owns LoroDoc, applies SheetSnapshot
                         inside commits, fires "teg-update" CustomEvent on window
    canvas/
      tinctures.ts     — SVG <pattern> elements for all 10 heraldic tinctures
      layout.ts        — LayoutState: mutable region/node positions; drag handling
      canvas.ts        — TegCanvas: full SVG renderer + ResizeObserver + mouse events
    elements/
      teg-app.ts       — Root Lit shell: owns TegBridge + TegCanvas, routes events
      teg-toolbar.ts   — Reload + Fixpoint + Source + Open buttons
      teg-inspector.ts — Inspector / Permissions / Log tabs (log entries are clickable)
  wasm-pkg/            — Output of `npm run wasm` (wasm-pack --target web)
```

### Data flow

```
.teg source text
    │
    ▼ (Rust, teg-lang::parser::parse)
PropagationEngine
    │
    ▼ (Rust, teg-lang::wasm_schema::SheetSnapshot::from_engine)
SheetSnapshot  ──── JSON-serializable; HashMap<id, Record> per entity type
    │
    ▼ (WASM boundary, serde-wasm-bindgen with serialize_maps_as_objects)
JavaScript SheetSnapshot object
    │
    ▼ (TegBridge.applySnapshot → LoroDoc.commit)
LoroDoc  ──── seven named containers (sheet, regions, nodes, edges,
    │         ref_edges, macros, log); full history via Loro CRDT
    │
    ├──▶ TegCanvas.render()  ─── SVG DOM rebuilt from LoroDoc + LayoutState
    │
    └──▶ teg-inspector._render*()  ─── Lit reactive re-render of sidebar
```

### The Loro document schema

The Loro document is the **shared artifact** — the authoritative state of the Phemic sheet, its full history, and the basis for future collaboration and time-travel.

| Container | Loro type | Contents |
|---|---|---|
| `sheet` | LoroMap | `"meta"` → JSON `SheetMeta` (mode, root_region_id) |
| `regions` | LoroMap | hex-id → JSON `RegionRecord` |
| `nodes` | LoroMap | hex-id → JSON `NodeRecord` |
| `edges` | LoroMap | hex-id → JSON `EdgeRecord` |
| `ref_edges` | LoroMap | hex-id → JSON `RefEdgeRecord` |
| `macros` | LoroMap | hex-id → JSON `MacroRecord` |
| `log` | LoroList | append-only; each item JSON `LogEntry` |

All IDs are 16-character lowercase hex strings (zero-padded `u64`). State containers are replaced wholesale on each snapshot; the log is append-only and accumulates full history across reloads.

### The macro system

Macros are the mechanism by which TEG-Lang becomes a full **modal graph rewrite system**:

- **Macros are graph elements**: inscribed on the sheet by the Graphist, recorded in the dialogue log, and subject to the four inference permissions. They carry a tincture that makes their modal force explicit.

- **Tincture-stratified firing**: a Fur-class macro fires unconditionally (a necessary rule). A Color-class macro fires only when the Interpreter requests it (a possible rule). A Metal-class macro fires once on first match (a deterministic actual-world fact).

- **Preserved variables**: a pattern variable `$x` in both LHS and RHS denotes a preserved node — it survives the rewrite and may gain new edges. Variables only in LHS are removed; variables only in RHS are inserted fresh. This is analogous to the "interface" in Double Pushout graph rewriting.

- **Higher-order potential**: a macro whose RHS contains another macro definition produces macros that generate macros. A Fur-class higher-order rule unconditionally produces new rewrite rules on every fixpoint pass.

---

## Background and origins

TEG-Lang is a direct implementation of Charles Sanders Peirce's *Tinctured Existential Graphs* (c. 1905–1906, Ms 292, Ms 295). The core thesis — stated by Peirce and taken here as a design constraint rather than a philosophical commitment — is that **ontological mode of being is positional**: a term's type is not an annotation that travels with it, but is determined entirely by the *region* it is inscribed in and the *tincture* of that region.

The tincture taxonomy (Metals, Colors, Furs) maps directly to a three-class modal hierarchy: actuality, possibility, necessity. The two cut types (verso/recto) correspond to modal negation and factual negation respectively — the same topological gesture, differing only in whether the excised surface is overturned. The dialogue model (Graphist inscribes, Interpreter applies permissions) is Peirce's own, and shapes the evaluation architecture throughout.

The most immediately useful parts of this framework are the ones above: stratified regions, auto-firing necessary rules, and a shared mutable artifact as the program state. The deeper metaphysics (cross-region reference semantics, the interrogative `vert` tincture, compelled vs. commanded necessity) is live research.

---

## Project status

| Phase | Status | Description |
|---|---|---|
| 1 | ✅ locked | Core data structures (tinctures, cuts, regions, sheets) |
| 2 | ✅ locked | Dialogue engine (four permissions, fixpoint propagation, dialogue log) |
| 3 | ✅ locked | egui renderer (heraldic patterns, cut boundaries, edges, layout) |
| 4 | ✅ locked | Parser and CLI (`teg-run`) |
| 5 | ✅ locked | Interactive editor (drag nodes, selection, permission panel, log viewer) |
| 6 | ✅ locked | Tincture-sensitive inference rules (IterationBridgeRule, ModalDerivationRule) |
| 7 | ✅ locked | Cross-region Kripke semantics (AccessibilityFrame, SemanticModel, ModalAffirmation) |
| 8 | ✅ locked | Macros as first-class graph citizens (SubgraphPattern, MacroDef, modal graph rewrite) |
| 9 | ✅ locked | Web editor — WASM bridge, Loro CRDT document, SVG canvas, Lit shell |

### Phase 9 detail — Web editor

The web editor makes the engine accessible without any native toolchain. Key engineering decisions:

- **`teg-wasm` crate** — thin `wasm-bindgen` wrapper over `PropagationEngine`; compiles to WASM with `--target web` via `wasm-pack`. The `render` module and all `egui`/`eframe` dependencies are gated behind `features = ["native-viewer"]` and excluded from the WASM build.

- **`SheetSnapshot` as wire format** — every mutating WASM call returns a complete `SheetSnapshot` (all regions, nodes, edges, macros, log). The JS side applies it wholesale to the Loro doc. `serde-wasm-bindgen` is configured with `serialize_maps_as_objects(true)` so `HashMap<String, V>` round-trips as a plain JS `{}` object, not a JS `Map`.

- **Loro CRDT as the canonical state store** — the `LoroDoc` is the single source of truth for all rendering and the inspector. It records the full change history of every session; time-travel to any prior sheet state is available via `doc.checkout(version)` when needed in a future phase.

- **Lit 3 with legacy decorators** — `experimentalDecorators: true` + `useDefineForClassFields: false` must be passed to esbuild via `tsconfigRaw` in `vite.config.ts`. The tsconfig setting alone is not sufficient because Vite's esbuild transform path does not read `tsconfig.json` for these flags.

- **ResizeObserver-driven layout** — the Rust auto-layout is called once on connect and re-called whenever the canvas container changes size (first paint, window resize). This avoids the stale-size problem where `getBoundingClientRect()` returns zero before the shadow DOM paints.

---

## References

- Peirce, C.S. — Ms 292, Ms 295, Ms 490 (~1906)
- Peirce, C.S. — *Collected Papers* 4.553–4.584
- Roberts, Don D. — *The Existential Graphs of Charles S. Peirce* (1973)
- Zeman, J.J. — *The Graphical Logic of C.S. Peirce* (1964)
- Shin, Sun-Joo — *The Iconic Logic of Peirce's Graphs* (2002)
- Ehrig, H., et al. — *Fundamentals of Algebraic Graph Transformation* (2006) — for DPO graph rewriting background
