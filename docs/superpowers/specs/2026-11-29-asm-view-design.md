# Machine-code stepping (`asm` view) — design

2026-11-29. Follow-on to the machine code panel (`docs/superpowers/specs/2026-11-24-machine-code-panel-design.md`) and
the roadmap's *Browser stepping for emitted machine code* entry
(`docs/superpowers/plans/2026-07-19-redextape-roadmap.md`): a top-level executable `asm` view that steps Redextape's
actual emitted machine code one CPU instruction at a time in the browser, starting with Cranelift's x86-64 Linux SysV
output executed by a strictly lazy-loaded Blink WASM emulator. Written against `main` at `b93dd54`, informed by the
passing throwaway browser prototype (`findings.md`, 2026-11-29).

## §1 Intent, goals, non-goals, anti-goals

**Why.** The `clif` view steps Cranelift IR and its passive `machine code` panel disassembles Cranelift's emitted bytes,
highlighting rows by the CLIF step rather than running the machine instructions. The user wants to step the real emitted
bytes in the browser—watching the actual CPU instruction pointer, registers, stack, taken branches, and `rt_*` runtime
calls execute—while keeping the initial site download lightweight unless the user invokes machine-code execution.

**Goals.**

- G1. A new executable view (`Leg` and `PaneKind`: `asm`), off by default, placed in the app header to the right of
  `clif` (and to the right of `llvm` once the `llvm` view merges).
- G2. Pickers inside the `asm` view for **emitter** (`clif | llvm`), **ISA** (`x86-64 | arm64`, extensible to more ISAs
  later), and **optimisation level** (`as built | optimised`, matching Cranelift's `opt_level = none` and `speed`), plus
  display toggles for x86-64 `AT&T | Intel` syntax and raw instruction bytes.
- G3. Real single-instruction CPU stepping for `clif` + `x86-64` (Linux System V ABI) in both *as built* and *optimised*
  listings, executing the actual emitted bytes in Blink WASM (`jart/blink`, ISC-licensed), with full `History` ring
  recording, lookahead, scrubbing/rewind, `⏮ ◀ ▶ ⏭`, `[continue]` on cap trips, and share links.
- G4. **Strictly lazy-loaded.** Initial page load, opening `λ`/`rxm`/`TM`/`clif`/`llvm`, and opening CLIF's existing
  passive `machine code` panel fetch **zero** Blink bytes. The Blink executor package is fetched only on user intent for
  or opening of an executable `asm` view (or restoring a workspace/share link containing one).
- G5. **Single runtime truth.** All 11 `rt_*` runtime imports execute through `redextape-native-rt`'s `Runtime` compiled
  to WASM (no second JS copy of heap, box, tick, depth, cap, or fault semantics), and finished runs decode through
  `decode_rxm_ty` and agree with the native/CLIF oracle across the corpus.
- G6. **Honest links & stepping.** Mapped instructions link both ways at rxm `pc` (with source highlights on the active
  instruction's construct); unmapped instructions (prologues, epilogues, regalloc moves, exit paths) remain steppable
  and show no false source highlight.
- G7. **Keep CLIF's passive machine-code panel intact for now** so existing CLIF layouts, share links, and tests remain
  unchanged (removal of the passive CLIF panel is planned as a follow-on after `asm` ships).

**Non-goals.** Executing `arm64` instructions in this first piece (Blink emulates x86-64 only; `arm64` in `asm` shows
its linked disassembly with an explicit "no browser executor for arm64 yet" notice). Emitting or executing LLVM machine
code (the `llvm` choice in the emitter picker is disabled/marked unavailable until browser LLVM emission exists).
Editable `asm` copies (`asm` is read-only, like `clif`). Replacing or removing CLIF's passive `machine code` panel.
Shipping a custom Emscripten (`emcc`) toolchain stage in `Dockerfile` or CI right away.

**Anti-goals** — it fails even if it works if:

- Loading the default workspace, or opening/stepping `λ`, `rxm`, `TM`, `clif`, `llvm`, or CLIF's passive `x86-64 | arm64`
  machine-code panel fetches any Blink asset.
- `pkg/` or `pkg-clif/` grows, or any ISA/executor code enters either.
- A second implementation of Redextape's runtime semantics (heap cells, boxes, step/depth caps, fault messages, or value
  decoding) appears in JS/TS.
- Any Cranelift flag or emitted byte differs from `redextape-native`'s snapshot gate (`codegen::jit_flags`).
- An unsupported instruction, unresolved relocation, CPU signal (`SIGILL`, `SIGSEGV`, `SIGFPE`), or unknown import is
  silently skipped instead of halting the run with a clear diagnostic naming the instruction/import.
- Any GPLv2-only dependency (such as Unicorn) enters the repository or bundle (Redextape is `GPL-3.0-only`).

## §2 What exists (and prototype evidence)

- **Emitted bytes & disassembly.** `redextape_native::machine_code(prog, listing, target)`
  (`crates/redextape-native/src/module_free.rs:189`) already returns `Vec<MachineFunction>` with raw pre-relocation
  `bytes`, `ranges: Vec<CodeRange>` (`start..end -> pc`), and `relocs: Vec<CodeReloc>` (`offset, callee, absolute`),
  verified byte-for-byte against all 652 snapshot functions. `redextape_mc::machine_listing` (`crates/redextape-mc/src/lib.rs`)
  decodes them via `iced-x86` / `yaxpeax-arm` into `McListing` rows. `crates/redextape-mc-wasm` builds `pkg-mc-x86-64/`
  and `pkg-mc-arm64/`.
- **Runtime.** `crates/redextape-native-rt` (`Runtime<VecTags<WordTag>>`) already compiles for `wasm32-unknown-unknown`
  with `link-names` off (used by `redextape-clif`) and owns all 11 `rt_*` operations, `raise_cap(caps, Tripped)`, and
  `decode_rxm_ty`.
- **Web leg & lazy-loading machinery.** `web/src/legs.ts` (`LEG_NAME`, `LEGS`, `perLeg`, `mapLegs`, `unhandled`) and
  `web/src/layout.ts` (`KIND_ORDER`, `HEADER_ORDER`, `KIND_WORD`) use TypeScript exhaustiveness so adding `asm` to `Leg`
  identifies every table and switch. `web/src/clif-intent.ts` (`watchIntent`), `web/src/clif-loader.ts`, and
  `web/src/session-worker.ts` already lazily load `pkg-clif/`, `pkg-mc-x86-64/`, and `pkg-mc-arm64/` via literal
  `import()` calls. `MachineViewChrome`, `ListingPanel`, `MachineRow`, `valuesPanel`, `callStackPanel`, and `heapPanel`
  are reusable building blocks. `grammars/*.wasm` in `Dockerfile:55-61` establishes the precedent for committed WASM
  assets whose C source is rebuilt out-of-band by a documented script.
- **Prototype verification (2026-11-29).** A throwaway browser prototype ran `web/src/examples/sum-to.rxt` (`opt_level =
  none`, snapshot hashes `7ba464d32c38f80c` and `c7db5923fe18aa07`) in Playwright Chromium `156.0.8078.4` and Firefox
  `157.0` using ISC-licensed Blink (`robalb/blink` `2a8d116` / `robalb/x86-64-playground` `9aabe1b`):
  - Extra emulator assets: `blinkenlib.wasm` (245,502 B raw / **94,131 B gzip-9**) + `blinkenlib.js` (202,420 B raw /
    **51,713 B gzip-9**) = **447,922 B raw / 145,844 B (142.4 KiB) gzipped**.
  - Stepping worked end-to-end: 150 real CPU steps, 34 unmapped steps with zero false highlights, multi-instruction rxm
    `pc` spans, 10 taken branches + exit fall-through, RIP-relative constant-pool read (`cmovbq`), 7 `rt_*` calls
    (`rt_enter`, 5× `rt_tick`, `rt_leave`) via `retq` trampolines, real cap-trip (`caps.steps = 2`), and negative checks
    for step bound, unsupported import, and `ud2` (`SIGILL`).

## §3 Decisions

Taken with the user on 2026-11-29:

- **D1. Placement & name:** A dedicated top-level view (`Leg` and `PaneKind`: `asm`), off by default, placed in the header
  to the right of `clif` (and to the right of `llvm` once `llvm` merges). CLIF's existing passive `machine code` panel
  stays as-is for now and is planned for removal in a follow-on after `asm` ships.
- **D2. Pickers inside `asm`:** Emitter (`clif | llvm`, starting with `clif` active and `llvm` disabled/coming soon),
  ISA (`x86-64 | arm64`, extensible later), and optimisation level (`as built | optimised`).
- **D3. Executor & lazy loading:** Start with Blink (`jart/blink`, ISC) for `x86-64`. Blink and any future executor are
  strictly lazy-loaded via `import()` on intent/open and never fetched on initial load or by unrelated views.
- **D4. Runtime call stepping:** Atomic on the `callq *%reg` instruction—stepping `callq *%reg ; u0:N rt_*` executes the
  call, runs the real `redextape-native-rt` host function, runs the trampoline `retq`, and lands on the next instruction
  with updated registers/heap/flags and a call note on that frame (so every recorded frame maps to a real listing row,
  matching CLIF).
- **D5. Approach 1 (§3.1):** Pinned ISC `blinkenlib` lazy module + `redextape-native-rt` WASM bridge in `pkg-mc-x86-64`.
- **D6. Raw untagged words at the x86-64 level (1a):** `registers` shows bare 64-bit words with no synthetic pointer
  tags or `← %reg` heap back-references; `heap` shows all cells and boxes with `cons` tails tagged as lists and
  `head`/box slots as bare numbers; final result decoding and result-cell reachability/highlighting are driven by the
  program's static `Ty` (`decode_rxm_ty`), so nested lists (`List<List<T>>`) decode and mark accurately without a
  per-ISA shadow-tagger.
- **D7. Leg-wide `(emitter, target, listing)`, per-pane display (2a):** `(emitter, target, listing)` are leg-wide per
  session for `asm` (independent of `clif`'s `clifListing`, synced across all `asm` panes, stored in `program-store.ts`
  and `share-link.ts`), while `syntax` (`AT&T | Intel`) and `bytes` remain per-leaf in `AsmDisplay`. This plugs `asm`
  directly into Redextape's existing `Leg`, `SessionLegs`, `History`, `Streams`, and share-link `Positions` machinery.

### §3.1 Approaches considered

| | Approach | Why not / why |
|---|---|---|
| 1 | Pinned ISC `blinkenlib` (lazy `import()`, committed like `grammars/*.wasm` with a rebuild script) + raw `machine_code` export & `redextape-native-rt` WASM bridge in `pkg-mc-x86-64`, recorded into the existing `History` ring | **Chosen**: ISC licence compatible with `GPL-3.0-only`, 142.4 KiB gzipped lazy payload, zero new CI/Docker toolchain (`emcc`), zero duplicated runtime logic, and full reuse of `History`/rewind/`[continue]`/share links |
| 2 | Custom slim `jart/blink` C wrapper compiled via Emscripten (`emcc`) in `Dockerfile` and CI | Deferred: trims ~40–60 KiB of Emscripten VFS/disassembler glue, but adds and maintains an Emscripten stage in `Dockerfile`, CI, and local dev setups. Can drop in behind Approach 1's worker seam later without changing the app design |
| 3 | Compile Blink's C sources into a single Rust+C `wasm32-unknown-unknown` package via `cc` | Rejected: Blink relies on Emscripten POSIX/libc (`sigsetjmp`, VFS/mmap); porting it off Emscripten is high risk for negligible gain |
| 4 | Unicorn (`@alexaltea/unicorn-js/x86`) | Rejected: `GPL-2.0-only` is legally incompatible with Redextape's `GPL-3.0-only`, and the bundle is far heavier |

## §4 What the user sees

```text
asm  [clif | llvm]  [x86-64 | arm64]  [as built | optimised]  ⋯  ✕
 step 42 / 150                                       ⏮  ◀  ▶  ⏭
       u0:12 sum_to.0  176 bytes
 0068  pc16       movabsq $0, %rcx  ; u0:7 rt_tick
 0072  pc16       movq %r12, %rdi
▶0075  pc16       callq *%rcx  ; u0:7 rt_tick
 0077  pc16       testq %rax, %rax
 registers          stack             heap
 rax = 0x0000000f   u0:12 sum_to.0    (cells & boxes
 rbx = 0x00000004   u0:11 $main        via native-rt)
 ...  ZF=0 CF=0
```

- **Header toggle.** `asm` (lowercase, matching `clif` and `llvm`) at the right end of `HEADER_ORDER` (view key `6` on
  current `main`, `7` once `llvm` merges). Off in the default workspace. Resting a moved pointer on `asm`, pressing it,
  or focusing it triggers intent fetch of `pkg-mc-x86-64` and `blinkenlib` (for the default `clif` + `x86-64`).
- **Bar pickers.** Three compact controls on the view's header bar (wrapping cleanly on narrow panes like `ClifPane`
  does):
  1. **Emitter:** `clif | llvm`. `clif` is active and default; `llvm` is disabled with a tooltip noting LLVM machine
     code is not yet emitted in the browser.
  2. **ISA:** `x86-64 | arm64` (each with its Linux ABI hint). Default `x86-64`. Resting/focusing `arm64` fetches
     `pkg-mc-arm64` on intent (never Blink). On `arm64`, the listing renders and links both ways through rxm `pc`, while
     the step bar is inactive and a status notice explains that no browser executor exists for `arm64` yet.
  3. **Optimisation level:** `as built | optimised` (Cranelift `opt_level = none` vs. `speed`; default `as built`).
     All three pickers (`emitter`, `target`, `listing`) are leg-wide per session for `asm` (D7)—independent of `clif`'s
     `clifListing`, synced across all open `asm` panes, and stored in `program-store.ts` and share links.
- **View `⋯` menu.** `AT&T | Intel` syntax radio/toggle (visible while `x86-64` is selected; toggles in place with no
  rebuild or re-record) and `machine code bytes` checkbox (off by default), stored per leaf in `AsmDisplay`.
- **Listing.** Reuses `ListingPanel` and `mc-view.ts` (`mcRows`, `mcLine`, `mcFunctionLine`): function headers, 4-digit
  hex offsets, rxm `pc` column (blank for unmapped instructions), optional bytes column, AT&T or Intel text, and `; u0:N
  callee` annotations. Marks the exact instruction row at the emulated CPU's live `(function, offset)` with the current
  play-head arrow/bar and follows it (with the standard wheel-detach and *follow current instruction* re-attach).
- **Bottom `MachineRow` panels (`registers`, `stack`, `heap`).**
  - **registers:** 64-bit x86-64 GPRs (`rax`, `rbx`, `rcx`, `rdx`, `rsi`, `rdi`, `rbp`, `rsp`, `r8`–`r15`), `rip`, and
    decoded `rflags` (`CF`, `ZF`, `SF`, `OF`), formatted as raw 64-bit values (D6; no synthetic pointer tags or `← %reg`
    back-references), highlighting registers changed on the last step. When the previous step was an atomic `rt_*` call,
    a concise call note shows the runtime call and return value (e.g. `rt_tick() → 0`).
  - **stack:** Redextape call frames newest-first (`u0:12 sum_to.0`, `u0:11 $main`, with return offset and frame `%rbp`),
    reusing `callStackPanel`.
  - **heap:** Reuses `heapPanel` from `redextape-native-rt`'s heap: cells and boxes are shown as allocated, with `cons`
    tails formatted as list pointers (`#N` / `nil`) and `head`/box slots as bare 64-bit words (D6); at halt, the
    decoded result and result-reachable cells are computed and marked from the program's static `Ty` via `decode_rxm_ty`.
    *2026-12-02 (function-results-web):* none for a type that holds a function, as on rxm.
- **Links & running focus.** Clicking any mapped row (`pc !== null`) pins that rxm `pc` with origin `'asm'`, marking
  the corresponding rxm/CLIF rows and source construct; pins from other views mark all `asm` rows of the pinned `pc`(s).
  Clicking an unmapped row links nothing. While stepping, `LINKED.asm.focusNode` resolves `frame.pc` through the
  `SourceMap`—returning `null` on unmapped instructions so the source editor shows **no false highlight**.
- **Readout strip & inspector.** Mirrors `clif`: while an executable `asm` view (`clif` + `x86-64`) is open, `asm`
  appears in the top readout strip and inspector (`asm <value> · N instructions`) and drives `result-mark.ts` on its
  final frame. When no `asm` view is open, while `target === 'arm64'`, or when the emulator stops with an internal or
  CPU-signal error, the `asm` readout row is omitted (so an emulator error never masquerades as a program fault).
- **End states & errors.**
  - Normal return from `$main`: decodes `%rax` with `decode_rxm_ty`, shows the value/result mark matching native/CLIF.
    *2026-12-02 (function-results-web):* `decode_rxm_ty_opaque`, so a function result, bare or in a list, reads `<fn>`
    with `%rax` marked, as on rxm.
  - Cap trip: stops immediately at the `callq` instruction that tripped the cap (without stepping the native unwind exit
    path, matching CLIF §4). Matching `rxm` and `clif` (`rxmRecordEnd` / `Streams.continue`), **only `rt_tick` (`Steps`)
    maps to `capped` with `[continue]`** (extending by `EXTEND_STEPS = 100_000` via `Runtime::raise_cap`); `rt_enter`
    (`Stack`) maps to terminal `stack-full` and `rt_cons`/`rt_box` (`Heap`) map to terminal `heap-full` with no
    `[continue]`.
  - Runtime fault (`rt_head`/`rt_tail`/`rt_box_get`/`rt_box_set`): stops at the `callq` (or `rt_faulted`) with the exact
    `HeapFault` message from `redextape-native-rt`.
  - Program declined by `machine_code` / `redextape-mc` (e.g. jump table or unsupported lowering): shows the decline's
    words in the listing area, matching `ClifPane`.
  - Emulator error (CPU signal such as `SIGILL`/`SIGSEGV`/`SIGFPE`, unresolved relocation, unknown import, or internal
    step safety limit): halts recording and displays an explicit error notice naming the function, offset, instruction
    bytes, and signal/reason.
  - Package load failure: shows the standard load-error notice with Retry.
- **Help & licences.** `KIND_GLOSS`, `help.html`, and `third-party-licences.json` / `licences.html` gain entries for the
  `asm` view and Blink (ISC licence, both Justine Tunney and Alberto Ventafridda notices).

## §5 Rust & WASM

### §5.1 Executable artifact in `redextape-mc`

Add `McExecutable` to `crates/redextape-mc` (behind the `x86` feature initially, target-neutral struct):

- `listing: McListing` (the exact rows `machine_listing` already builds, so display and execution can never disagree)
- `functions: Vec<McExecFunction>`: per function, `{ id: u32, name: String, label: String, bytes: Vec<u8>, ranges: Vec<CodeRange>, relocs: Vec<CodeReloc> }`
- `rt_imports: Vec<McRtImport>`: `RtFn::ALL` metadata (`index`, `symbol`, `word_params`, `returns_word`)
- `safe_depth: u64`: frame-size-aware recursion bound computed from `redextape-native`'s `shared.rs` frame estimate
  against Blink's guest stack budget (`kStackSize = 8 MiB` in `blink/tunables.h`, minus a conservative `1 MiB` margin =
  `7 MiB`), so `rt_enter` always trips `stack-full` cleanly before deep or fat-frame recursion can overflow Blink's
  guest stack (`SIGSEGV`).

`redextape-native::machine_code` is reused untouched; no Cranelift flags change.

### §5.2 `NativeRuntime` WASM bridge in `crates/redextape-mc-wasm`

Under the `x86` feature of `redextape-mc-wasm` (so `pkg-mc-arm64/` and `pkg-clif/` and `pkg/` are unaffected):

- Export `machineCodeExecutable(input, listing) -> Result<JsValue, JsValue>` returning `McExecutable`.
- Export a `#[wasm_bindgen]` `NativeRuntime` handle wrapping `redextape_native_rt::Runtime<VecTags<WordTag>>` (with
  `default-features = false` on `redextape-native-rt` so `link-names` is off, matching `redextape-clif`), `Ty`, and
  `Caps`:
  - `new(caps, safe_depth, ty_json)` initializes `Runtime::with_depth_cap(caps, caps.stack.min(safe_depth))` so guest
    recursion always trips `rt_enter` before Blink's 8 MiB stack can overflow.
  - `call(rt_index: u32, arg0: u64, arg1: u64) -> RtCallResult` dispatches all 11 `RtFn` variants (`rt_cons`, `rt_head`,
    `rt_tail`, `rt_is_empty`, `rt_box`, `rt_box_get`, `rt_box_set`, `rt_tick`, `rt_enter`, `rt_leave`, `rt_faulted`)
    directly into `Runtime`'s real methods. Per D6, `cons` tags its tail argument as `WordTag::List` and its head as
    `WordTag::Value`; `new_box` and `box_set` tag their stored word as `WordTag::Value`. Returns `{ ok, returns_word,
    value, tripped?: 'tick' | 'enter' | 'alloc', fault?: string }`.
  - `raise_cap(caps)` delegates to `Runtime::raise_cap(caps, Tripped::Tick)` for `[continue]` on `Steps` caps,
    preserving `depth_cap = caps.stack.min(safe_depth)`.
  - `heap_window(window)` and `decode_result(raw_word, window)` reuse `redextape-wire` / `redextape-core`'s windowed
    heap view and `decode_rxm_ty` + `decoded_value` (with result-reachable cells walked via `Ty` so nested `List<List<T>>`
    results highlight every reachable cell accurately without `WordTag` on `head`).
- Measure and enforce the 1 MB gzipped size check on `pkg-mc-x86-64/` after adding `NativeRuntime` (expected delta:
  a few KiB gzipped since `redextape-core` and `redextape-wire` are already linked or lightweight).

## §6 Blink executor & Web

### §6.1 Vendored Blink package & lazy loading

- Place pinned `blinkenlib.js`, `blinkenlib.wasm`, `LICENSE-blink.txt`, `LICENSE-x86-64-playground.txt`, and a
  reproducible `scripts/update-blink.sh` (recording upstream repos and commit SHAs) in `web/vendor/blink/` (or
  `executors/blink/`, copied in `Dockerfile` stage 2 beside `grammars/`).
- In `web/src/session-worker.ts`, add a dedicated lazy loader (`blinkLoader`, same pattern as `clifLoader`) with a
  literal `import('../vendor/blink/blinkenlib.js')`.
- **Two independent lazy loads:**
  - CLIF's passive `machine code` panel continues to load ONLY `pkg-mc-x86-64` or `pkg-mc-arm64`.
  - `asm` view intent/open loads `pkg-mc-x86-64` **and** `blinkLoader` when `emitter === 'clif' && target === 'x86-64'`,
    and ONLY `pkg-mc-arm64` when `target === 'arm64'`.
- Update `licences-scan.test.ts` and `third-party-licences.json` so Blink's ISC notices are audited and displayed on
  `licences.html`.

### §6.2 Worker execution & recording (`web/src/asm-exec.ts` + `session-worker.ts`)

- **ELF64 loader & relocation patcher:** Reuses the prototype's static ELF64 builder (`BASE_VADDR = 0x400000`, entry
  harness `call $main; int3` at `0x400f00`, 256-byte-aligned functions from `0x401000`, 16-byte `retq` runtime
  trampolines on the next page). Explicitly validates every `CodeReloc` (`Abs8` and `X86CallPCRel4` with `0xe8` opcode
  and signed 32-bit range check); any unknown relocation or callee fails cleanly.
- **Step loop & atomic `rt_*` calls:**
  - Each `AsmStepper.step()` advances Blink by one real x86-64 instruction via `_blinkenlib_stepi()`.
  - When `RIP` enters a `rt_*` trampoline slot right after `callq *%reg`:
    1. Validate `%rdi === RUNTIME_HANDLE` (SysV ABI).
    2. Call `NativeRuntime.call(rtIndex, rsi, rdx)`.
    3. If `tripped` is set: do **not** step the trampoline `retq`—leave the emulated CPU poised at the trampoline with
       `RxmCap::Steps` (`tick` → `RecordEnd = 'capped'`, continuable via `[continue]`, which calls
       `NativeRuntime.raise_cap(...)`, re-invokes `rt_tick`, writes `%rax`, steps `retq`, and resumes cleanly),
       `RxmCap::Stack` (`enter` → terminal `stack-full`), or `RxmCap::Heap` (`alloc` → terminal `heap-full`).
    4. If `fault` is latched: record the faulted frame and stop as `Fault(msg)`.
    5. Otherwise write `%rax` (when `returns_word`), step the real `retq` in the trampoline to pop the caller's return
       address back into `RIP`, and attach the call note (`rt_symbol`, args, return value) to the step's `AsmState`.
  - Track the live call stack by matching `call` (pushing `{ func, returnOffset, rbp }`) and `ret` (popping), cross-checked
    against `%rbp`/`%rsp`.
  - Enforce a per-step-chunk safety bound and trap every non-step Blink signal (`SIGILL`, `SIGSEGV`, `SIGFPE`, `SIGBUS`,
    `SIGXCPU`) into an explicit `Error` stop naming function, offset, bytes, and signal.
- **Recording & `History` integration:**
  - `asm` joins `Leg` (`LEG_NAME.asm = 'asm'`, excluded from `COPY_LEGS` like `clif`, recorded only while an `asm` view
    is open—never slowing compiles when no `asm` view is shown!).
  - Each recorded `AsmState` frame holds `{ step, func, offset, row, pc, regs, flags, changedRegs, stack, heap, rtNote,
    status }` sized by `asmFrameBytes` into the existing 32 MiB `History` ring, with lookahead recording (`LOOKAHEAD_HIGH`
    / `LOOKAHEAD_LOW`), `rewind`, `extend`, and `⏭` run-to-end.
  - Switching `as built | optimised` or `x86-64 | arm64` re-records the `asm` leg alone from step 0 (matching CLIF's
    listing switch).
  - The one-occupant / resource-drop discipline frees `NativeRuntime` when the session drops or re-compiles.

### §6.3 `AsmPane`, links, persistence, and build wiring

- `AsmPane` (`web/src/asm-pane.ts`) extends `MachineViewChrome` and composes `ListingPanel` + `MachineRow`
  (`registers`, `stack`, `heap`), reusing `mc-view.ts` and `machine-panels.ts`.
- `LINKED.asm` (`web/src/linked-legs.ts`): row click calls `linkInstr(pc, 'asm')`; `rows(l, pin)` highlights the pinned
  `pc` (or all construct `pc`s); `focusNode(frame, index)` resolves `frame.pc` (returning `null` on unmapped rows).
- `AsmDisplay` in `workspace.ts` (per leaf): `{ syntax?: 'att' | 'intel', bytes?: boolean }`, defaults `{ syntax: 'att',
  bytes: false }`. The leg-wide `asm` config `{ emitter: 'clif' | 'llvm', target: McTarget, listing: Listing }` (defaults
  `{ emitter: 'clif', target: 'x86-64', listing: 'as-built' }`) lives beside `clifListing` in `program-store.ts` and
  `share-link.ts` (D7); older workspaces and share links without `asm` read unchanged.
- Build/CI wiring: `Dockerfile`, `web/package.json`, `scripts/check-all.sh`, `licences-scan.test.ts`,
  `third-party-licences.json`, `docs/architecture.md`, `docs/development.md`, `web/help.html`.

## §7 Order

Two PRs (matching the machine-code panel's split):

1. **PR 1 — Runtime bridge, Blink executor & oracle (no UI).**
   - `McExecutable` + `NativeRuntime` in `redextape-mc` / `redextape-mc-wasm` (`pkg-mc-x86-64/`).
   - Vendored ISC `blinkenlib` + `scripts/update-blink.sh` + licence wiring + `Dockerfile` copy.
   - `web/src/asm-exec.ts` (ELF64 loader, relocations, Blink stepper, atomic `rt_*` calls, `[continue]` cap-raise, signal
     handling).
   - Verification: Node + Playwright oracle running **every corpus program** at both `as-built` and `optimised` through
     Blink + `NativeRuntime` and asserting exact agreement with `run_rxm` / `compile_and_run` (value, fault text, or cap
     trip), plus `[continue]` and negative tests (`SIGILL`, bad relocation, step cap). Record `pkg-mc-x86-64` and Blink
     gzipped sizes.
2. **PR 2 — `asm` leg, worker recording & `AsmPane`.**
   - `asm` added to `Leg`/`PaneKind`, worker lazy loading + recording, `AsmPane`, `LINKED.asm`, `AsmDisplay` persistence
     & share links, help & licences pages.
   - Full browser test suite in Chromium and Firefox (including zero-fetch-without-intent tests).

## §8 Verification

- **Oracle agreement (PR 1):** Every program in the snapshot corpus (both `as-built` and `optimised`) runs in Blink +
  `NativeRuntime` and matches the native/CLIF outcome (value, heap-decoded list, fault text, or cap trip).
- **Zero fetch without intent (PR 2):** Browser tests verify that loading the default workspace, opening/stepping
  `λ`/`rxm`/`TM`/`clif`/`llvm`, and opening CLIF's passive `x86-64` and `arm64` machine-code panels make **zero**
  requests for `blinkenlib.{js,wasm}`; resting a moved pointer on, pressing, or focusing `asm` fetches `pkg-mc-x86-64`
  and `blinkenlib`; switching `asm` to `arm64` fetches `pkg-mc-arm64` alone.
- **Stepping & links (PR 2):** Browser tests verify individual CPU steps (including multiple x86-64 instructions on one
  rxm `pc`), unmapped prologue/epilogue rows with zero false source highlights, taken and not-taken branches, atomic
  `rt_*` calls updating heap/registers, `[continue]` past a cap trip, scrubbing back and `↺`, `AT&T | Intel` + bytes
  toggles, `arm64` non-executable listing notice, `llvm` disabled state, and bidirectional pins with `source`/`rxm`/`clif`.
- **Unchanged packages:** `pkg/` and `pkg-clif/` remain unaffected; no snapshot changes; `cargo tree` for both shows no
  ISA.
- **Cross-browser:** All browser tests pass in both Chromium and Firefox.

## §9 Left to the builder

- Exact `AsmState` wire shape and `asmFrameBytes` sizing heuristic within the 32 MiB `History` ring.
- Exact layout of the `registers` panel (2-column grid vs. compact table, flag chip formatting, decimal hover/inline
  hints).
- Exact wording of loading, `arm64`-no-executor, `llvm`-unavailable, and CPU-signal error notices.
- How `AsmStepper` cleans up Blink's Emscripten VFS `/program` between re-compiles.
- Whether `scripts/update-blink.sh` fetches pinned upstream artifacts by SHA-256 or runs Emscripten in a container to
  rebuild them.

## §10 Designer's calls

Settled by the designer, open to the user's correction:

- **`arm64` in `asm` is selectable and lists/links its disassembly** (fetching `pkg-mc-arm64` on intent) with an
  explicit notice that browser execution is x86-64-only for now, rather than hiding `arm64` from the ISA picker.
- **`llvm` appears in the emitter picker as disabled with an explanatory tooltip** rather than omitted, so the emitter
  choice is visible and wired for the future LLVM machine-code piece.
- **Bottom panels are `registers`, `stack` (Redextape call frames), and `heap` (via `redextape-native-rt`)**, matching
  `RxmPane` and `ClifPane`'s 3-panel `MachineRow` rather than adding a 4th raw memory hex-dump panel in v1.
- **`asm` sits at the right end of `HEADER_ORDER`** (key `6` on current `main`, shifting to `7` if `llvm` merges first).
- **Frame-size-aware `depth_cap` against Blink's 8 MiB guest stack** (`kStackSize` in `blink/tunables.h`, minus a 1 MiB
  margin, using `redextape-native`'s `shared.rs` estimate), so deep/fat-frame recursion trips `rt_enter` (`stack-full`)
  cleanly instead of hitting a Blink `SIGSEGV`.
- **Cap-trip `[continue]` matches `rxm` and `clif`**: only `rt_tick` (`Steps`) maps to `capped` with `[continue]`
  (`EXTEND_STEPS = 100_000`), while `rt_enter` (`Stack`) and `rt_cons`/`rt_box` (`Heap`) are terminal `stack-full` /
  `heap-full`. Execution pauses at the tripping `callq` without stepping Cranelift's unwind exit block.
- **Readout strip & inspector match `clif`**: `asm` appears in the readout strip and inspector whenever an executable
  `asm` view is open (`asm <value> · N instructions`), lights `result-mark.ts` on its final frame, and omits its readout
  row when closed, on `arm64`, or on an emulator/signal error (shown inside `AsmPane` rather than as a program fault).
