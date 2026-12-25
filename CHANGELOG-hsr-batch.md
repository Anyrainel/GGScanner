# HSR relic batch-marking support & new-UI adaptation

Adapts GGScanner to the current Honkai: Star Rail relic (遗器) UI and adds a
reliable, resumable batch workflow for marking discard/lock on relics using a
pre-scored sequence from the GGArtifact web app.

All changes compile on stable Rust (`build-msvc.bat`, EXITCODE=0). Verified live
on a 3000-relic backpack: 1490 discard + 803 lock marks applied, 0 errors, no
premature stops.

## What & why

### 1. New `POST /batch` endpoint — ordinal-driven bulk marking
The web app decides discard/lock per relic; the scanner walks the backpack in
scan order and applies marks. Unlike the matcher-based `/manage` protocol, this
path trusts the sequence and uses only cheap identity checks (set / level /
main-stat name), a spot-check every 100 items, and an equipped-state guard.
- New file `experimental/hsr/src/batch.rs` (request/result types, SHA-256
  sequence fingerprint, atomic progress persistence).
- `scanner.rs`: `batch_apply` / `batch_apply_inner` / `batch_toggle_selected` /
  `batch_identity_matches`; sequential O(n) walk instead of re-entering the
  backpack per card.
- `hsr_server.rs`: `/batch` route + `Job::Batch`; `star_rail_worker.rs`:
  `run_batch_request`.
- `lib.rs`: register `batch` module; `scanner_export.rs`: export `mainstat_name`.

### 2. True checkpoint resume
`data/hsr_batch_progress.json` stores `sequenceKey` (fingerprint of count +
every action), `lastUid`, and running totals, atomically after every applied
card. On resume with a matching key, the full 40-minute scan is skipped and the
scanner walks straight to the saved ordinal.

### 3. Root-cause fix: batch must not use pixel-exact single-item validation
Batch marking reused the manager path's `recapture_and_validate_pre_click`,
which requires the panel to be pixel-identical across two frames. HSR's idle
animation (glow / selection breathing) makes that fail every few cards
(`HSR-MANAGER-PRECLICK-DRIFT`). Batch now validates only the selected cell
(row/column) and icon readability, and re-reads the icon state up to 4 times to
let the toggle animation settle. This was the change that turned repeated
early stops into a clean full run.

### 4. New-UI adaptation (HSR changed its layout & OCR-visible glyphs)
- `layout.rs`: relic tab is now a **9-column** grid (was 8); added
  `gear_backpack_grid()` with measured centers/strides. Fixes "first cell not
  selected".
- `ocr_factory.rs` + `model.rs`: added `create_ocr_model_digits` /
  `PPOCRModel::new_digits` — same ONNX weights, non-digit dictionary entries
  blanked, so greedy CTC cannot emit Chinese glyphs into numeric fields. Fixes
  quantity `2999→299` and level `+15→套`. Gear level & inventory quantity now
  use the digit-only recognizers (`ocr.rs`).
- `scanner.rs`: quantity OCR can overshoot the real count; tolerate it.
- `scanner.rs`: reading the equipped-owner is best-effort (a failed owner lookup
  no longer aborts the whole scan); Character-page return frame validated.

### 5. Matcher / idempotency correctness (manager path)
- `Cargo.toml` ×3: `serde_json` with `float_roundtrip` so JS-computed values
  round-trip identically — fixes `IDEMPOTENCY_KEY_MISMATCH`.
- `manager.rs`: main-stat matching uses tolerance 0.1 (web `toFixed(3)` then
  ratio×100 vs raw float); substats stay strict (1e-6) to avoid mis-pairing.
- `reference.rs`: main-stat display matching accepts 0.01 absolute tolerance.
- `manager.rs`: `equipment_allows_mutation` — when the new UI can't read the
  equipped icon (`None`), trust the web `locationKey=null` authorization;
  `Some(true)` still blocks. Added `ManagerMutationDevice::read_at` incremental
  relocation with strict fingerprint checks (fallback to full reread on drift).
- `manager.rs`: `ensure_device_attended` re-acquires foreground focus a few
  times before giving up (another window flashing to front no longer aborts).

### 6. Tests
- `manager_flow.rs` (+200) and `hsr_server.rs` (+51): cover `/batch` routing,
  uid range/duplicate validation, float round-trip, main-stat tolerance, and
  equipped-authorization rules.

## File list (16 modified + 1 new)
```
application/Cargo.toml
application/src/gui/star_rail_worker.rs
application/src/hsr_server.rs
application/tests/hsr_server.rs
experimental/hsr/Cargo.toml
experimental/hsr/src/layout.rs
experimental/hsr/src/lib.rs
experimental/hsr/src/manager.rs
experimental/hsr/src/ocr.rs
experimental/hsr/src/reference.rs
experimental/hsr/src/scanner.rs
experimental/hsr/src/scanner_export.rs
experimental/hsr/tests/manager_flow.rs
genshin/Cargo.toml
genshin/src/scanner/common/ocr_factory.rs
yas/src/ocr/paddle_paddle_model/model.rs
experimental/hsr/src/batch.rs   (new)
```

## Notes for maintainers
- The branch in this checkout is `fix/float-roundtrip-idempotency`; remote
  `origin` points at `https://github.com/Anyrainel/GGScanner.git`. Fork/PR as
  appropriate.
- `/batch` request body is the `sequence.json` produced by the web scoring step:
  `{"count":3000,"actions":[{"uid":1,"action":"discard"|"lock"|"skip",
  "equipped":false,"set_id":"...","slot":"...","level":15,"mainstat":"ATK",
  "location":""}]}`. uid is 1-based scan order.
- The scanner requires the HSR window to stay foreground during an attended
  operation; the batch path retries focus acquisition but a persistent focus
  steal will still stop it (by design).
- Batch applies discard/lock marks only; it never performs final decomposition.
