/**
 * Browser-tier setup: give the tester page the app's stylesheet.
 *
 * VITEST'S BROWSER MODE SERVES ITS OWN HTML, NOT THIS PROJECT'S `index.html`, and `index.html` is the
 * only place `style.css` is referenced (`<link rel="stylesheet" href="/src/style.css">` — `main.ts`
 * does not import it, deliberately, so the stylesheet loads from `<head>` rather than after the module
 * and the page does not flash unstyled). Without this file every browser test would run against a
 * completely unstyled DOM.
 *
 * THAT IS NOT A COSMETIC DIFFERENCE FOR THE STATE TABLE. The TM view's flex rules are what bound
 * the scroll container; without them the box lays out at its full content height, and a test
 * asserting that virtualization renders few rows would be measuring a table that draws every row
 * instead of the geometry the app actually ships.
 *
 * Importing the stylesheet here makes the browser tier test the real thing. It is a `setupFiles` entry
 * rather than an import in `main.ts` because the `<head>` link is the right production loading order
 * and this is a test-harness gap, not an application one.
 */
import '../../src/style.css'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { serializeWorkspace } from '../../src/workspace'
import { programBeforeFlags } from '../program-before-flags'
import { fourViewWorkspace } from './harness'

/**
 * Browser-tier setup, part two: give every test file its own `Storage`, not the browser's real one.
 *
 * `localStorage` IS SCOPED TO AN ORIGIN, NOT TO A TEST FILE, AND VITEST RUNS BROWSER FILES CONCURRENTLY
 * IN ONE ORIGIN — the evidence for the concurrency half being the suite's own timing, where the
 * wall-clock duration is less than half the sum of its per-file test time. Every browser test file
 * gets its own page (`main()` runs once per page, since ES module imports are cached, and Vitest gives
 * each test FILE its own page) — but every page is the same origin, and therefore the same
 * `localStorage`, so one file's write to it is visible to every sibling that mounts `main()`.
 *
 * CLEARING THE SHARED KEYS BEFORE A FILE'S OWN MOUNT IS NOT ENOUGH, because the window it needs to
 * close is the WIDEST one in `main()`, not the narrowest. `main()` AWAITS `init()` — a wasm fetch and
 * instantiation — and the storage reads sit AFTER that await, so the gap between a sibling's
 * `removeItem()` and its own read spans the whole wasm load. No ordering of synchronous clears on
 * either side of that gap can shrink it; only not sharing the key can.
 *
 * REPLACING `window.localStorage` FOR THIS FILE'S OWN PAGE, RATHER THAN CLEARING THE SHARED ONE, IS WHAT
 * ACTUALLY CLOSES IT — and it is forced rather than fastidious. `setupFiles` are imported and fully run
 * BEFORE the test file's own module body is (`@vitest/runner`'s `collectTests` awaits `runSetupFiles`
 * before it calls `runner.importFile(filepath, "collect")`), and each browser test file gets its own
 * page, so the `Storage` installed here is this file's own for its entire run — nothing a sibling does to
 * the real store, on either side of this file's mount, can reach it or be reached by it. That ordering is
 * what a handful of files rely on to seed a value into storage before they mount `main()`.
 *
 * THE SHIM IS A COMPLETE `Storage`, NOT A PARTIAL STUB — `length`, `clear`, `getItem`, `key`,
 * `removeItem`, `setItem` — because `appearance.ts` reads and writes through it during `main()` too, and
 * a stub missing one of those fails in a way that looks like an app bug rather than a harness one.
 */
const cell = new Map<string, string>()
const shim: Storage = {
  get length() {
    return cell.size
  },
  clear: () => cell.clear(),
  getItem: (k: string) => cell.get(k) ?? null,
  key: (i: number) => [...cell.keys()][i] ?? null,
  removeItem: (k: string) => {
    cell.delete(k)
  },
  setItem: (k: string, v: string) => {
    cell.set(k, v)
  },
}
Object.defineProperty(window, 'localStorage', { value: shim, configurable: true })

/**
 * Browser-tier setup, part three: every file starts on `let x: Nat = 40; x + 2`, the program it was written against.
 *
 * **A FIRST VISIT OPENS ON THE FIRST-LOAD EXAMPLE** (Plan 7 part 6a spec §4.4), and every file's storage above
 * starts empty, so every file that mounts the app would start on `sum_to(5)`: a longer first compile in all of
 * them, and a different program in the ones that never type one of their own. `let x: Nat = 40; x + 2` is stored here
 * instead, as a returning visitor's would be. `first-load.test.ts` removes it before it mounts, and a file that
 * clears storage before its mount starts on the example too.
 *
 * **IT IS STORED UNDER `unary` DELIBERATELY, AND THAT IS NOT THE DEFAULT ENCODING.** `unary` is the encoding these
 * files were written and measured against. The page gives it to its TM views, so a file that keeps this program starts
 * them under `unary`; a file that removes it or clears storage starts on the example under the default.
 */
shim.setItem(PROGRAM_STORAGE_KEY, programBeforeFlags({ text: 'let x: Nat = 40; x + 2', encoding: 'unary' }))

/**
 * Browser-tier setup, part four: every file starts on all four views, the arrangement it was written against.
 *
 * **A FIRST VISIT OPENS ON THE SOURCE BESIDE THE TM VIEW** (the view layouts spec §8), and every file's storage
 * above starts empty, so every file that mounts the app would start on two views, and a file that names `lambda-0`
 * or `rxm-0` names a view that page does not hold. The workspace a four-view page stored is stored here instead, as
 * a returning visitor's would be: all four views in two rows, Explorer, the focus on the λ view. A file about what
 * a first visit shows removes it before it mounts, as `first-load-views.test.ts` does, and a file that clears
 * storage before its mount starts on the two views too.
 *
 * **THIS IS PART THREE'S MOVE, AND IT HAS PART THREE'S COST**: a file kept green by a stored start says nothing about
 * the start a visitor gets, and a case that says "the default" while it reads these four views is true of this seed
 * and of nothing a visitor meets. A file that asserts on the default itself — what *reset preset* restores, what a
 * fresh workspace holds — has to be written against the default, not this seed.
 */
shim.setItem(LAYOUT_STORAGE_KEY, serializeWorkspace(fourViewWorkspace()))

/**
 * Browser-tier setup, part five: every face Instrument draws the app's text in is loaded before a file runs.
 *
 * **A FACE ARRIVES AFTER THE TEXT THAT ASKS FOR IT** (`font-display: swap` in `fonts.css`): until then the text is laid
 * out in the next face in its stack, which for a glyph only STIX Two Math has is whatever the OS has. A test that
 * measured the header, or anything beside it, in that window would hold a figure from a face the app does not ship,
 * and one that differs from machine to machine. Vitest's tester page carries none of `index.html`'s preloads, so
 * nothing else starts these loads before a file mounts the app. Each is asked for with the text that selects it:
 * Inter's faces by subset (`A` for Latin, `λ` for Greek), STIX Two Math by its `unicode-range`.
 */
await Promise.all([
  document.fonts.load('400 1em "Inter"', 'Aλ'),
  document.fonts.load('600 1em "Inter"', 'Aλ'),
  document.fonts.load('400 1em "Hack"', 'A'),
  document.fonts.load('700 1em "Hack"', 'A'),
  document.fonts.load('400 1em "STIX Two Math"', '→↗▾◐⚠'),
])
