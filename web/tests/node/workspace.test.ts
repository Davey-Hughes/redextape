import { describe, expect, it, vi } from 'vitest'
import { treeKey } from '../../src/arrangements'
import {
  closeLeaf,
  defaultArrangement,
  defaultLayout,
  type LayoutNode,
  leaves,
  serializeLayout,
  splitLeaf,
} from '../../src/layout'
import type { OldSettings } from '../../src/view-flags'
import {
  asmDisplay,
  DEFAULT_SPEED,
  type DisplayLeg,
  defaultFocus,
  defaultWorkspace,
  flagsOf,
  isSpeed,
  kindLine,
  LEG_DISPLAY,
  legDisplayOf,
  linesOf,
  linkedWorkspace,
  ownOf,
  PRESETS,
  parseWorkspace as parseStored,
  presetOf,
  SPEEDS,
  type Switches,
  serializeWorkspace,
  undoneFlags,
  type ViewFlags,
  WORKSPACE_VERSION,
  type Workspace,
  withLegDisplay,
  withLegDisplaysKept,
  withLines,
  withoutWidths,
  withPanel,
  withPanelSizes,
  withSettingsAsFlags,
} from '../../src/workspace'
import { fourViews, fourViewWorkspace } from '../browser/harness'

/** `parseWorkspace` where every flags line is one the build takes. */
const parseWorkspace = (raw: string | null) => parseStored(raw, () => true)

/** All four views, two rows of two — the tree these cases are written against; `defaultLayout()` is two views. */
const FOUR = fourViews()
const SPLIT = splitLeaf(FOUR, 'lambda-0', 'row', 'pane-1', 'tm')
/** The four views and a CLIF view beside the rxm view. */
const WITH_CLIF = splitLeaf(FOUR, 'rxm-0', 'row', 'clif-0', 'clif')
const WITH_ASM = splitLeaf(FOUR, 'rxm-0', 'row', 'asm-0', 'asm')

describe('presetOf', () => {
  it('names the three presets and calls the other five combinations custom', () => {
    const all: Switches[] = []
    for (const steps of ['view', 'bar'] as const)
      for (const views of ['tiles', 'stage'] as const)
        for (const readout of ['strip', 'inspector'] as const) all.push({ steps, views, readout })
    const named = all.map(presetOf)
    expect(named.filter((p) => p !== null).sort()).toEqual(['debugger', 'explorer', 'stage'])
    expect(named.filter((p) => p === null)).toHaveLength(5)
    expect(presetOf(PRESETS.explorer)).toBe('explorer')
    expect(presetOf(PRESETS.debugger)).toBe('debugger')
    expect(presetOf(PRESETS.stage)).toBe('stage')
  })
})

describe('the speed ladder', () => {
  it('runs from 1/s to 5,000/s with 8/s the default', () => {
    expect(SPEEDS[0]).toBe(1)
    expect(SPEEDS[SPEEDS.length - 1]).toBe(5000)
    expect(DEFAULT_SPEED).toBe(8)
    expect(isSpeed(8)).toBe(true)
    expect(isSpeed(9)).toBe(false)
    expect(isSpeed('8')).toBe(false)
  })
})

describe('defaultFocus', () => {
  it('is the first leaf that is not the source, and the source leaf only when there is no other', () => {
    expect(defaultFocus(FOUR)).toBe('lambda-0')
    expect(defaultFocus(defaultLayout('wide'))).toBe('tm-0')
    expect(defaultFocus({ kind: 'leaf', id: 'source', pane: 'source' })).toBe('source')
  })

  /** An rxm view is a view like the others: a `defaultFocus` that took the first λ or TM leaf would pass it over. */
  it('is the rxm leaf where that is the first leaf that is not the source', () => {
    expect(defaultFocus(defaultArrangement(['source', 'rxm'], 'wide'))).toBe('rxm-0')
    expect(defaultFocus(defaultArrangement(['rxm', 'tm'], 'wide'))).toBe('rxm-0')
    expect(defaultFocus({ kind: 'leaf', id: 'rxm-0', pane: 'rxm' })).toBe('rxm-0')
  })
})

describe('parseWorkspace', () => {
  it('migrates a version 1 layout: the tree kept, Explorer, speed 8, the first view focused, no panels', () => {
    const ws = parseWorkspace(serializeLayout(SPLIT))
    expect(ws).not.toBeNull()
    expect(ws?.tree).toEqual(SPLIT)
    expect(ws?.switches).toEqual(PRESETS.explorer)
    expect(ws?.speed).toBe(8)
    expect(ws?.focused).toBe('lambda-0')
    expect(ws?.panels).toEqual({})
  })

  it('round-trips version 2', () => {
    const ws = {
      tree: SPLIT,
      switches: PRESETS.stage,
      speed: 250 as const,
      focused: 'pane-1',
      panels: { 'tm-0': { rules: false } },
      panelSizes: { 'tm-0': { rules: 2.5, diagram: 0.5 } },
      inspector: false,
      display: { 'pane-1': { layout: 'outline' as const, vars: 'debruijn' as const, map: 'minimap' as const } },
      tmDisplay: { 'tm-0': { level: 'local' as const, edges: 'chips' as const } },
      clifDisplay: {},
      asmDisplay: {},
      llvmDisplay: {},
      flags: { 'tm-0': { kind: 'tm' as const, line: '--encoding binary' } },
      arrangements: { 'source+tm': defaultLayout('tall') },
    }
    const raw = serializeWorkspace(ws)
    expect(JSON.parse(raw).version).toBe(WORKSPACE_VERSION)
    expect(parseWorkspace(raw)).toEqual(ws)
  })

  it.each([
    ['nothing stored', null],
    ['not JSON', '{'],
    ['an unknown version', JSON.stringify({ version: 3, tree: defaultLayout('wide') })],
    ['an invalid tree', JSON.stringify({ version: 1, tree: { kind: 'split', dir: 'row', children: [], sizes: [] } })],
  ])('returns null for %s', (_what, raw) => {
    expect(parseWorkspace(raw)).toBeNull()
  })

  const valid = (): Record<string, unknown> => JSON.parse(serializeWorkspace(defaultWorkspace('wide')))
  it.each([
    [
      'an unknown switch value',
      (e: Record<string, unknown>) => ({ ...e, switches: { steps: 'side', views: 'tiles', readout: 'strip' } }),
    ],
    ['a missing switch', (e: Record<string, unknown>) => ({ ...e, switches: { steps: 'view', views: 'tiles' } })],
    ['a speed off the ladder', (e: Record<string, unknown>) => ({ ...e, speed: 9 })],
    ['a focus naming no leaf', (e: Record<string, unknown>) => ({ ...e, focused: 'pane-9' })],
    [
      'a panel map keyed by a leaf not in the tree',
      (e: Record<string, unknown>) => ({ ...e, panels: { 'pane-9': { rules: true } } }),
    ],
    [
      'a panel state that is not a boolean',
      (e: Record<string, unknown>) => ({ ...e, panels: { 'tm-0': { rules: 'yes' } } }),
    ],
    // **AT VERSION 2, NOT ONLY THROUGH THE MIGRATION.** The `'an invalid tree'` row above is wrapped at
    // version 1, so it checks the migration branch's guard alone; a hand-edited version 2 envelope is
    // the reachable hazard, and an unvalidated tree reaches `applyLayout` — a split with one child
    // renders as a pane with wrong padding, and a source leaf under another id mints an empty section
    // beside the detached editor (`layout.ts`'s `validate` argues both).
    // EACH SPOILED TREE CARRIES A `focused` THAT ITS OWN LEAVES SATISFY. Otherwise the envelope is
    // refused by the focus check and the tree check is never reached, and these two rows would pass
    // against a `parseWorkspace` that took its version 2 tree entirely on trust.
    [
      'a version 2 tree whose source leaf is under another id',
      (e: Record<string, unknown>) => ({ ...e, tree: { kind: 'leaf', id: 'foo', pane: 'source' }, focused: 'foo' }),
    ],
    [
      'a version 2 tree whose sizes do not sum to 1',
      (e: Record<string, unknown>) => ({
        ...e,
        tree: {
          kind: 'split',
          dir: 'row',
          sizes: [0.9, 0.9],
          children: [
            { kind: 'leaf', id: 'lambda-0', pane: 'lambda' },
            { kind: 'leaf', id: 'tm-0', pane: 'tm' },
          ],
        },
        focused: 'lambda-0',
        panels: {},
      }),
    ],
  ])('rejects the whole envelope for %s', (_what, spoil) => {
    expect(parseWorkspace(JSON.stringify(spoil(valid())))).toBeNull()
  })
  // **A MISSING `inspector` IS NOT AN INVALID ONE.** A version 2 workspace stored before the field existed
  // has none; refusing it would reset every upgrading user's layout, which the version 2 envelope exists
  // to avoid (Plan 7 part 2 spec §3).
  it('defaults a missing inspector to open, and refuses one that is not a boolean', () => {
    const base = {
      version: 2,
      tree: SPLIT,
      switches: PRESETS.explorer,
      speed: 8,
      focused: 'lambda-0',
      panels: {},
    }
    expect(parseWorkspace(JSON.stringify(base))?.inspector).toBe(true)
    expect(parseWorkspace(JSON.stringify({ ...base, inspector: false }))?.inspector).toBe(false)
    expect(parseWorkspace(JSON.stringify({ ...base, inspector: 'yes' }))).toBeNull()
  })

  // **A MISSING `display` IS NOT AN INVALID ONE**, for `inspector`'s reason: a workspace stored before the
  // field existed has none, and refusing it would reset every upgrading user's layout.
  it('defaults a missing display to none stored, and refuses a malformed one', () => {
    const base = { version: 2, tree: SPLIT, switches: PRESETS.explorer, speed: 8, focused: 'lambda-0', panels: {} }
    expect(parseWorkspace(JSON.stringify(base))?.display).toEqual({})
    const good = { 'lambda-0': { layout: 'outline', vars: 'names', map: 'icicle' } }
    expect(parseWorkspace(JSON.stringify({ ...base, display: good }))?.display).toEqual(good)
    for (const bad of [
      { 'lambda-0': { layout: 'boxes', vars: 'names', map: 'icicle' } },
      { 'lambda-0': { layout: 'code', vars: 'names' } },
      { 'nowhere-9': { layout: 'code', vars: 'names', map: 'icicle' } },
      { 'lambda-0': { layout: 'code', vars: 'indices', map: 'icicle' } },
      { 'lambda-0': null },
      [],
    ]) {
      expect(parseWorkspace(JSON.stringify({ ...base, display: bad })), JSON.stringify(bad)).toBeNull()
    }
  })

  // **THE SAME FOR A TM VIEW'S DISPLAY.**
  it('defaults a missing TM display to none stored, and refuses a malformed one', () => {
    const base = { version: 2, tree: SPLIT, switches: PRESETS.explorer, speed: 8, focused: 'lambda-0', panels: {} }
    expect(parseWorkspace(JSON.stringify(base))?.tmDisplay).toEqual({})
    const good = { 'tm-0': { level: 'local', edges: 'chips' } }
    expect(parseWorkspace(JSON.stringify({ ...base, tmDisplay: good }))?.tmDisplay).toEqual(good)
    for (const bad of [
      { 'tm-0': { level: 'program', edges: 'boxes' } },
      { 'tm-0': { level: 'states', edges: 'arcs' } },
      { 'tm-0': { edges: 'arcs' } },
      { 'tm-0': { level: 'local', edges: 'chips', rules: 'wide' } },
      { 'nowhere-9': { level: 'program', edges: 'arcs' } },
      [],
    ]) {
      expect(parseWorkspace(JSON.stringify({ ...base, tmDisplay: bad })), JSON.stringify(bad)).toBeNull()
    }
  })

  it('reads a TM display with the rules’ form, and keeps the rest of one stored without it', () => {
    const base = { version: 2, tree: SPLIT, switches: PRESETS.explorer, speed: 8, focused: 'lambda-0', panels: {} }
    for (const own of [
      { level: 'local', edges: 'chips' },
      { level: 'local', edges: 'chips', rules: 'split' },
      { level: 'local', edges: 'chips', rules: 'compact' },
    ]) {
      const ws = parseWorkspace(JSON.stringify({ ...base, tmDisplay: { 'tm-0': own } }))
      if (ws === null) throw new Error(`refused ${JSON.stringify(own)}`)
      expect(ws.tmDisplay).toEqual({ 'tm-0': own })
      expect(JSON.parse(serializeWorkspace(ws)).tmDisplay).toEqual({ 'tm-0': own })
    }
  })

  // **AND FOR A CLIF VIEW'S.**
  it('defaults a missing CLIF display to none stored, and refuses a malformed one', () => {
    const base = { version: 2, tree: WITH_CLIF, switches: PRESETS.explorer, speed: 8, focused: 'clif-0', panels: {} }
    expect(parseWorkspace(JSON.stringify(base))?.clifDisplay).toEqual({})
    const good = { 'clif-0': { layout: 'exact' } }
    expect(parseWorkspace(JSON.stringify({ ...base, clifDisplay: good }))?.clifDisplay).toEqual(good)
    for (const bad of [{ 'clif-0': { layout: 'wide' } }, { 'clif-0': {} }, { 'nowhere-9': { layout: 'exact' } }, []]) {
      expect(parseWorkspace(JSON.stringify({ ...base, clifDisplay: bad })), JSON.stringify(bad)).toBeNull()
    }
  })

  // **AND FOR A VIEW'S SHARES** (the view layouts spec §11.4): absent in every workspace stored before a boundary
  // could be dragged, and held to `parsePanels`' rules where present. A share is a finite number above 0.
  it('defaults missing panel sizes to none stored, and refuses a malformed one', () => {
    const base = { version: 2, tree: SPLIT, switches: PRESETS.explorer, speed: 8, focused: 'lambda-0', panels: {} }
    expect(parseWorkspace(JSON.stringify(base))?.panelSizes).toEqual({})
    const good = { 'lambda-0': { term: 1.25, map: 0.75 }, 'pane-1': {} }
    expect(parseWorkspace(JSON.stringify({ ...base, panelSizes: good }))?.panelSizes).toEqual(good)
    for (const bad of [
      { 'lambda-0': { term: 0 } },
      { 'lambda-0': { term: -1 } },
      { 'lambda-0': { term: '1' } },
      { 'lambda-0': { term: null } },
      { 'lambda-0': { term: true } },
      { 'nowhere-9': { term: 1 } },
      { 'lambda-0': null },
      { 'lambda-0': [1, 2] },
      [],
      null,
      1,
    ]) {
      expect(parseWorkspace(JSON.stringify({ ...base, panelSizes: bad })), JSON.stringify(bad)).toBeNull()
    }
    // NOT FINITE: JSON has no way to write one but a number too large to hold, which reads as `Infinity`.
    const raw = JSON.stringify({ ...base, panelSizes: { 'lambda-0': { term: 1 } } }).replace('"term":1', '"term":1e999')
    expect(JSON.parse(raw).panelSizes['lambda-0'].term, 'precondition: the share reads as Infinity').toBe(
      Number.POSITIVE_INFINITY,
    )
    expect(parseWorkspace(raw), 'a share that is not finite').toBeNull()
  })

  it('opens the inspector for a migrated version 1 layout', () => {
    expect(parseWorkspace(serializeLayout(SPLIT))?.inspector).toBe(true)
  })
})

describe('serializeWorkspace', () => {
  it('drops the panel state and the display of a leaf that has left the tree, and a focus on one', () => {
    const outline = { layout: 'outline' as const, vars: 'names' as const, map: 'icicle' as const }
    const ws = {
      ...fourViewWorkspace(),
      focused: 'pane-9',
      panels: { 'pane-9': { rules: false }, 'tm-0': { rules: false } },
      display: { 'pane-9': outline, 'lambda-0': outline },
      tmDisplay: {
        'pane-9': { level: 'program' as const, edges: 'chips' as const },
        'tm-0': { level: 'program' as const, edges: 'chips' as const },
      },
    }
    const back = JSON.parse(serializeWorkspace(ws))
    expect(back.panelSizes, 'no field while no view holds a share').toBeUndefined()
    const sized = { ...ws, panelSizes: { 'pane-9': { rules: 3 }, 'tm-0': { rules: 2.5, diagram: 0.5 } } }
    expect(JSON.parse(serializeWorkspace(sized)).panelSizes).toEqual({ 'tm-0': { rules: 2.5, diagram: 0.5 } })
    expect(
      JSON.parse(serializeWorkspace({ ...ws, panelSizes: { 'pane-9': { rules: 3 } } })).panelSizes,
      'no field where the one view that held a share has left the tree',
    ).toBeUndefined()
    expect(back.panels).toEqual({ 'tm-0': { rules: false } })
    expect(back.display).toEqual({ 'lambda-0': outline })
    expect(back.tmDisplay).toEqual({ 'tm-0': { level: 'program', edges: 'chips' } })
    expect(back.focused).toBe('lambda-0')
    expect(back.inspector).toBe(true)
    expect(JSON.parse(serializeWorkspace({ ...ws, inspector: false })).inspector).toBe(false)
  })

  /** Written out rather than built from the types: this text is what a returning user's browser already holds. */
  it('reads and writes a stored version 2 workspace’s display settings unchanged', () => {
    const stored = `{
      "version": 2,
      "tree": {
        "kind": "split",
        "dir": "row",
        "sizes": [0.5, 0.5],
        "children": [
          { "kind": "leaf", "id": "lambda-0", "pane": "lambda" },
          { "kind": "leaf", "id": "tm-0", "pane": "tm" }
        ]
      },
      "switches": { "steps": "view", "views": "tiles", "readout": "strip" },
      "speed": 8,
      "focused": "lambda-0",
      "panels": {},
      "inspector": true,
      "display": { "lambda-0": { "layout": "outline", "vars": "debruijn", "map": "minimap" } },
      "tmDisplay": { "tm-0": { "level": "local", "edges": "chips" } }
    }`
    const display = { 'lambda-0': { layout: 'outline', vars: 'debruijn', map: 'minimap' } }
    const tmDisplay = { 'tm-0': { level: 'local', edges: 'chips' } }
    const ws = parseWorkspace(stored)
    if (ws === null) throw new Error('the stored workspace was refused')
    expect(ws.display).toEqual(display)
    expect(ws.tmDisplay).toEqual(tmDisplay)
    const written = JSON.parse(serializeWorkspace(ws))
    expect(written.display).toEqual(display)
    expect(written.tmDisplay).toEqual(tmDisplay)
  })
})

describe('a CLIF display', () => {
  it('is written for a view in the tree and read back, and dropped for one that has left it', () => {
    const exact = { layout: 'exact' as const }
    const ws = { ...defaultWorkspace('wide'), tree: WITH_CLIF, focused: 'clif-0', clifDisplay: { 'clif-0': exact } }
    expect(JSON.parse(serializeWorkspace(ws)).clifDisplay).toEqual({ 'clif-0': exact })
    expect(parseWorkspace(serializeWorkspace(ws))?.clifDisplay).toEqual({ 'clif-0': exact })
    const gone = { ...ws, clifDisplay: { 'pane-9': exact } }
    expect(JSON.parse(serializeWorkspace(gone)).clifDisplay).toEqual({})
    expect(legDisplayOf(withLegDisplay(ws, 'clif', 'clif-0', { layout: 'compact' }), 'clif', 'clif-0')).toEqual({
      layout: 'compact',
    })
  })
})

describe('an asm display', () => {
  it('defaults a missing asmDisplay to none stored, round-trips syntax and bytes, prunes dead leaves, and refuses malformed entries', () => {
    const base = { version: 2, tree: WITH_ASM, switches: PRESETS.explorer, speed: 8, focused: 'asm-0', panels: {} }
    expect(parseWorkspace(JSON.stringify(base))?.asmDisplay).toEqual({})
    expect(asmDisplay({})).toEqual({ syntax: 'att', bytes: false, focus: false, ripChange: false })
    expect(asmDisplay({ syntax: 'intel', bytes: true, focus: true, ripChange: true })).toEqual({
      syntax: 'intel',
      bytes: true,
      focus: true,
      ripChange: true,
    })

    const intel = { syntax: 'intel' as const, bytes: true, focus: true, ripChange: true }
    const ws = { ...defaultWorkspace('wide'), tree: WITH_ASM, focused: 'asm-0', asmDisplay: { 'asm-0': intel } }
    expect(JSON.parse(serializeWorkspace(ws)).asmDisplay).toEqual({ 'asm-0': intel })
    expect(parseWorkspace(serializeWorkspace(ws))?.asmDisplay).toEqual({ 'asm-0': intel })

    const gone = { ...ws, asmDisplay: { 'pane-9': intel, 'asm-0': intel } }
    expect(JSON.parse(serializeWorkspace(gone)).asmDisplay).toEqual({ 'asm-0': intel })
    expect(
      legDisplayOf(
        withLegDisplay(ws, 'asm', 'asm-0', { syntax: 'att', bytes: false, focus: false, ripChange: false }),
        'asm',
        'asm-0',
      ),
    ).toEqual({
      syntax: 'att',
      bytes: false,
      focus: false,
      ripChange: false,
    })

    for (const bad of [
      { 'asm-0': { syntax: 'nasm' } },
      { 'asm-0': { bytes: 'yes' } },
      { 'asm-0': { focus: 'yes' } },
      { 'asm-0': { ripChange: 'yes' } },
      { 'asm-0': [] },
      { 'nowhere-9': intel },
      [],
    ]) {
      expect(parseWorkspace(JSON.stringify({ ...base, asmDisplay: bad })), JSON.stringify(bad)).toBeNull()
    }
  })
})

describe('an llvm display', () => {
  const tree: LayoutNode = { kind: 'leaf', id: 'llvm-0', pane: 'llvm' }
  const ws = { ...defaultWorkspace('wide'), tree, focused: 'llvm-0' }

  it('is none stored in a workspace stored before the field, which opens as it was, and in a new one', () => {
    const { llvmDisplay, ...before } = JSON.parse(serializeWorkspace(ws))
    expect(llvmDisplay, 'precondition: a field it is written with now').toEqual({})
    const opened = parseWorkspace(JSON.stringify(before))
    expect(opened).toEqual(ws)
    expect(opened?.llvmDisplay).toEqual({})
    expect(parseWorkspace(serializeLayout(tree))?.llvmDisplay, 'a version 1 layout').toEqual({})
  })

  it('is written for a view in the tree and read back, on or off, and dropped for one that has left it', () => {
    for (const own of [{ stepSetup: true }, { stepSetup: false }, {}]) {
      const stored = serializeWorkspace(withLegDisplay(ws, 'llvm', 'llvm-0', own))
      expect(JSON.parse(stored).llvmDisplay).toEqual({ 'llvm-0': own })
      expect(parseWorkspace(stored)?.llvmDisplay).toEqual({ 'llvm-0': own })
    }
    const gone = withLegDisplay(ws, 'llvm', 'pane-9', { stepSetup: true })
    expect(JSON.parse(serializeWorkspace(gone)).llvmDisplay).toEqual({})
  })

  it('refuses a malformed one', () => {
    const stored = JSON.parse(serializeWorkspace(ws))
    for (const bad of [
      { 'llvm-0': { stepSetup: 'yes' } },
      { 'llvm-0': { stepSetup: null } },
      { 'llvm-0': [] },
      { 'llvm-0': null },
      { 'nowhere-9': { stepSetup: true } },
      [],
      null,
    ]) {
      expect(parseWorkspace(JSON.stringify({ ...stored, llvmDisplay: bad })), JSON.stringify(bad)).toBeNull()
    }
  })
})

describe('the views’ flags', () => {
  const BINARY: ViewFlags = { kind: 'tm', line: '--encoding binary' }
  const O2: ViewFlags = { kind: 'rxm', line: '-O2' }
  const withFlags = (flags: Workspace['flags']): Workspace => ({ ...fourViewWorkspace(), flags })
  /** The four views' workspace as stored, with `flags` as its flags, whatever they are. */
  const holding = (flags: unknown): string =>
    JSON.stringify({ ...JSON.parse(serializeWorkspace(fourViewWorkspace())), flags })

  it('are written and read back, each line asked about as its own kind’s', () => {
    const ws = withFlags({ 'tm-0': BINARY, 'rxm-0': O2 })
    const accepts = vi.fn(() => true)
    expect(parseStored(serializeWorkspace(ws), accepts)).toEqual(ws)
    expect(accepts.mock.calls).toEqual([
      ['tm', '--encoding binary'],
      ['rxm', '-O2'],
    ])
  })

  it('are null in a workspace stored without them, of either version, and in the default one', () => {
    expect(defaultWorkspace('wide').flags).toBeNull()
    expect(parseWorkspace(serializeLayout(SPLIT))?.flags).toBeNull()
    const raw = serializeWorkspace(fourViewWorkspace())
    expect('flags' in JSON.parse(raw), 'no key is written for null').toBe(false)
    expect(parseWorkspace(raw)?.flags).toBeNull()
  })

  it('are not null once a workspace has them, though no view has a line', () => {
    expect(parseWorkspace(serializeWorkspace(withFlags({})))?.flags).toEqual({})
  })

  it('lose a line the build refuses, and the rest of the workspace stays', () => {
    const ws = { ...withFlags({ 'tm-0': BINARY, 'rxm-0': O2 }), panels: { 'tm-0': { rules: false } } }
    expect(parseStored(serializeWorkspace(ws), (kind) => kind !== 'tm')).toEqual({ ...ws, flags: { 'rxm-0': O2 } })
    expect(parseStored(serializeWorkspace(ws), () => false)).toEqual({ ...ws, flags: {} })
  })

  it('lose a line over 512 bytes without asking about it', () => {
    const accepts = vi.fn(() => true)
    for (const line of [' '.repeat(513), '“'.repeat(171)])
      expect(parseStored(holding({ 'tm-0': { kind: 'tm', line } }), accepts)?.flags).toEqual({})
    expect(accepts).not.toHaveBeenCalled()
    const full = { kind: 'tm', line: ' '.repeat(512) }
    expect(parseStored(holding({ 'tm-0': full }), accepts)?.flags, 'a line of 512').toEqual({ 'tm-0': full })
  })

  it('are told of where a line is not taken, for its length or by the build', () => {
    const refused = vi.fn()
    const stored = holding({ 'tm-0': { kind: 'tm', line: ' '.repeat(513) }, 'rxm-0': O2, 'lambda-0': BINARY })
    parseStored(stored, (kind) => kind !== 'rxm', refused)
    expect(refused.mock.calls).toEqual([
      ['tm-0', 'tm'],
      ['rxm-0', 'rxm'],
    ])
  })

  it.each([
    ['a list', []],
    ['null', null],
    ['a string', '-O2'],
    ['a line alone', { 'tm-0': '-O2' }],
    ['an entry that is null', { 'tm-0': null }],
    ['an entry that is a list', { 'tm-0': ['tm', '-O2'] }],
    ['an entry with no line', { 'tm-0': { kind: 'tm' } }],
    ['an entry with no kind', { 'tm-0': { line: '-O2' } }],
    ['a line that is not a string', { 'tm-0': { kind: 'tm', line: 2 } }],
    ['a view with no flags', { 'lambda-0': { kind: 'lambda', line: '' } }],
    ['a kind there is none of', { 'tm-0': { kind: 'toString', line: '' } }],
    ['a leaf no tree holds', { 'nowhere-9': { kind: 'tm', line: '' } }],
  ])('refuse the workspace where they are, or hold, %s', (_what, flags) => {
    expect(parseStored(holding(flags), () => true)).toBeNull()
    expect(
      parseStored(holding(flags), () => false),
      'whatever the build takes',
    ).toBeNull()
  })

  it('are written for every live view, a parked one too, and for no other', () => {
    const ws = {
      ...defaultWorkspace('wide'),
      arrangements: { [treeKey(FOUR)]: FOUR },
      flags: { 'tm-0': BINARY, 'rxm-0': O2, 'pane-9': O2 },
    }
    const kept = { 'tm-0': BINARY, 'rxm-0': O2 }
    expect(JSON.parse(serializeWorkspace(ws)).flags).toEqual(kept)
    expect(parseWorkspace(serializeWorkspace(ws))?.flags).toEqual(kept)
    expect(JSON.parse(serializeWorkspace({ ...ws, arrangements: {} })).flags).toEqual({ 'tm-0': BINARY })
  })

  /** The keys of a stored workspace that a page from before flags knows; it ignores any other. */
  const BEFORE_FLAGS = [
    'version',
    'tree',
    'switches',
    'speed',
    'focused',
    'panels',
    'inspector',
    'display',
    'tmDisplay',
    'clifDisplay',
    'asmDisplay',
    'llvmDisplay',
    'panelSizes',
    'arrangements',
  ]

  it('leave every other field as a page from before them wrote and reads it', () => {
    const ws: Workspace = {
      ...fourViewWorkspace(),
      panels: { 'tm-0': { rules: false } },
      panelSizes: { 'rxm-0': { code: 0.5 } },
      arrangements: { 'source+tm': defaultWorkspace('wide').tree },
    }
    const stored = JSON.parse(serializeWorkspace({ ...ws, flags: { 'tm-0': BINARY } }))
    const known = Object.fromEntries(Object.entries(stored).filter(([key]) => BEFORE_FLAGS.includes(key)))
    expect(Object.keys(stored).filter((key) => !BEFORE_FLAGS.includes(key))).toEqual(['flags'])
    expect(JSON.stringify(known)).toBe(serializeWorkspace(ws))
    expect(parseWorkspace(JSON.stringify(known))).toEqual(ws)
  })

  it('are kept for a view whose id is __proto__', () => {
    const tree: LayoutNode = { kind: 'leaf', id: '__proto__', pane: 'rxm' }
    const flags = Object.fromEntries([['__proto__', O2]])
    const back = parseWorkspace(serializeWorkspace({ ...defaultWorkspace('wide'), tree, focused: '__proto__', flags }))
    if (back === null) throw new Error('the written workspace was refused')
    expect(flagsOf(back, '__proto__', 'rxm')).toBe('-O2')
  })

  it('of a view are its line while it is of the kind the line was written for, and that kind’s default otherwise', () => {
    const ws = parseWorkspace(serializeWorkspace(withFlags({ 'tm-0': BINARY })))
    if (ws === null) throw new Error('the written workspace was refused')
    expect(flagsOf(ws, 'tm-0', 'rxm'), 'switched to rxm').toBe('')
    expect(flagsOf(ws, 'tm-0', 'tm'), 'and back').toBe('--encoding binary')
    expect(flagsOf(ws, 'pane-9', 'tm'), 'a view with none stored').toBe('--encoding symbolic')
    expect(flagsOf(withFlags(null), 'tm-0', 'tm')).toBe('--encoding symbolic')
  })
})

describe('linkedWorkspace', () => {
  /** **STORAGE KEEPS WHAT A LINK LEAVES OUT**, so a view switched back has the line it had. */
  it('has the lines of the kinds the views on screen are now, and storage every live view’s', () => {
    const rxm = { kind: 'rxm', line: '-O2' } as const
    const tm = { kind: 'tm', line: '--encoding unary' } as const
    const ws: Workspace = {
      ...fourViewWorkspace(),
      flags: { 'tm-0': tm, 'rxm-0': tm, 'lambda-0': rxm, 'clif-0': { kind: 'clif', line: '-O1' } },
      arrangements: { [treeKey(WITH_CLIF)]: WITH_CLIF },
    }
    expect(linkedWorkspace(ws)).toEqual({ ...ws, arrangements: {}, flags: { 'tm-0': tm } })
    expect(parseWorkspace(serializeWorkspace(ws))?.flags).toEqual(ws.flags)
  })

  it('has none for a workspace from before views had flags', () => {
    expect(linkedWorkspace(fourViewWorkspace()).flags).toBeNull()
  })
})

describe('withSettingsAsFlags', () => {
  const SETTINGS: OldSettings = {
    encoding: 'unary',
    width: 8,
    listing: 'optimized',
    asmTarget: 'arm64',
    asmListing: 'optimized',
  }

  it('gives every live view its kind’s line, parked ones too', () => {
    const all = defaultArrangement(['source', 'lambda', 'rxm', 'tm', 'clif', 'llvm', 'asm'], 'wide')
    const ws = { ...defaultWorkspace('wide'), arrangements: { [treeKey(all)]: all } }
    expect(
      leaves(ws.tree).map((l) => l.id),
      'precondition: the others are parked',
    ).toEqual(['source', 'tm-0'])
    expect(withSettingsAsFlags(ws, SETTINGS)).toEqual({
      ...ws,
      flags: {
        'rxm-0': { kind: 'rxm', line: '' },
        'tm-0': { kind: 'tm', line: '--encoding unary --field-width 8' },
        'clif-0': { kind: 'clif', line: '--cranelift-opt speed' },
        'llvm-0': { kind: 'llvm', line: '' },
        'asm-0': { kind: 'asm', line: '--cranelift-opt speed --target arm64' },
      },
    })
    expect(ws.flags, 'the workspace it was given is left as it was').toBeNull()
  })

  it('leaves a workspace that has flags alone, though no view has a line', () => {
    for (const flags of [{}, { 'tm-0': { kind: 'tm', line: '--encoding binary' } }] as const) {
      const ws = { ...fourViewWorkspace(), flags }
      expect(withSettingsAsFlags(ws, SETTINGS)).toBe(ws)
    }
  })
})

/** Two TM views on screen, a third and a clif view parked, and what is stored for each. */
describe('the lines of a kind’s views', () => {
  const PARKED: LayoutNode = splitLeaf(
    splitLeaf(defaultLayout('wide'), 'tm-0', 'row', 'pane-3', 'tm'),
    'tm-0',
    'row',
    'clif-0',
    'clif',
  )
  const UNARY: ViewFlags = { kind: 'tm', line: '--encoding unary' }
  const BINARY: ViewFlags = { kind: 'tm', line: '--encoding binary' }
  const ws: Workspace = {
    ...fourViewWorkspace(),
    tree: SPLIT,
    arrangements: { [treeKey(PARKED)]: PARKED },
    flags: { 'pane-1': UNARY, 'pane-3': BINARY, 'rxm-0': UNARY },
  }
  /** The same with no TM view. */
  const NONE: Workspace = { ...ws, tree: closeLeaf(closeLeaf(SPLIT, 'tm-0'), 'pane-1'), arrangements: {} }

  it('are the first live view’s for the kind, one on screen before one parked, and the default for a kind with none', () => {
    expect(kindLine(ws, 'tm'), 'pane-1, which comes first in the tree').toBe('--encoding unary')
    const parked = { ...NONE, arrangements: ws.arrangements, flags: { 'tm-0': BINARY } }
    expect(kindLine(parked, 'tm'), 'a parked view').toBe('--encoding binary')
    const older: LayoutNode = { kind: 'leaf', id: 'pane-3', pane: 'tm' }
    const twice = {
      ...NONE,
      arrangements: { tm: older, ...ws.arrangements },
      flags: { 'tm-0': UNARY, 'pane-3': BINARY },
    }
    expect(kindLine(twice, 'tm'), 'the first of the views parked last').toBe('--encoding unary')
    expect(kindLine(NONE, 'tm'), 'no TM view').toBe('--encoding symbolic')
    expect(kindLine(ws, 'asm')).toBe('')
  })

  it('are rewritten on every live view, parked ones too, and on no other', () => {
    const asked: string[][] = []
    const flags = withLines(ws, (leaf, kind, own) => {
      asked.push([leaf, kind, own])
      return kind === 'tm' ? '--encoding binary' : own
    })
    expect(asked.sort()).toEqual([
      ['clif-0', 'clif', ''],
      ['pane-1', 'tm', '--encoding unary'],
      ['pane-3', 'tm', '--encoding binary'],
      ['rxm-0', 'rxm', ''],
      ['tm-0', 'tm', '--encoding symbolic'],
    ])
    // THE rxm VIEW KEEPS THE LINE IT HAD AS A TM VIEW, since its own did not change.
    expect(flags).toEqual({ 'tm-0': BINARY, 'pane-1': BINARY, 'pane-3': BINARY, 'rxm-0': UNARY })
    expect(
      withLines(ws, (_leaf, _kind, own) => own),
      'the same object where nothing changes',
    ).toBe(ws.flags)
  })

  it('can be a view’s whose id is __proto__', () => {
    const tree: LayoutNode = { kind: 'leaf', id: '__proto__', pane: 'tm' }
    const flags = withLines({ tree, arrangements: {}, flags: {} }, () => '--encoding binary')
    expect(Object.entries(flags ?? {})).toEqual([['__proto__', BINARY]])
  })

  it('go on to the workspace that follows: a view’s own, and to a view new to its kind the first one’s', () => {
    const lineFor = linesOf(ws)
    expect(lineFor('pane-3', 'tm', ''), 'a view that was there').toBe('--encoding binary')
    expect(lineFor('pane-9', 'tm', ''), 'a new view').toBe('--encoding unary')
    expect(lineFor('rxm-0', 'tm', ''), 'a view of another kind, though it was a TM view once').toBe('--encoding unary')
    expect(linesOf(ws, new Set(['pane-1', 'pane-3']))('pane-3', 'tm', ''), 'a closed view').toBe('--encoding symbolic')
    expect(linesOf(NONE)('rxm-0', 'tm', ''), 'the line it had, where no view of the kind is live').toBe(
      '--encoding unary',
    )
    expect(linesOf(NONE)('pane-9', 'tm', '')).toBe('--encoding symbolic')
  })
})

const tm = (line: string): ViewFlags => ({ kind: 'tm', line })

describe('withoutWidths', () => {
  it('takes a width out of every line, and nothing else', () => {
    const others: Workspace['flags'] = {
      'tm-1': tm('--encoding symbolic --reg-tapes 3'),
      'rxm-0': { kind: 'rxm', line: '-O2' },
      'llvm-0': { kind: 'llvm', line: '--no-opt tco' },
      'clif-0': { kind: 'clif', line: '--cranelift-opt speed' },
      'asm-0': { kind: 'asm', line: '--cranelift-opt speed --target arm64' },
    }
    const flags = {
      'tm-0': tm('--encoding binary --field-width 9 -O1'),
      'pane-1': tm('--encoding=unary --field-width=64'),
      ...others,
    }
    expect(withoutWidths(flags)).toEqual({
      'tm-0': tm('--encoding binary -O1'),
      'pane-1': tm('--encoding=unary'),
      ...others,
    })
  })

  it('leaves a workspace from before views had flags without them', () => {
    expect(withoutWidths(null)).toBeNull()
  })
})

describe('undoneFlags', () => {
  const [PINNED, AUTO] = [tm('--encoding unary --field-width 8'), tm('--encoding unary')]

  it('puts back each line that was changed, and takes out one that was given', () => {
    const was = { 'tm-0': PINNED, 'rxm-0': PINNED }
    const set = { 'tm-0': AUTO, 'rxm-0': AUTO, 'pane-1': AUTO }
    expect(undoneFlags({ was, set, now: set })).toEqual(was)
  })

  /** Each of the two gestures ends the `undo` of an example, so that no page shows these cases. */
  it('leaves a view split off since at its own line, and one switched to another kind since at its line there', () => {
    const now = { 'tm-0': tm('--encoding binary'), 'pane-1': { kind: 'rxm', line: '' }, 'pane-2': AUTO } as const
    expect(
      undoneFlags({ was: { 'tm-0': PINNED, 'pane-1': PINNED }, set: { 'tm-0': AUTO, 'pane-1': AUTO }, now }),
    ).toEqual(now)
  })

  it('gives a view closed since no line', () => {
    expect(undoneFlags({ was: { 'tm-0': PINNED }, set: { 'tm-0': AUTO }, now: {} })).toEqual({})
  })

  it('can be of a view whose id is __proto__', () => {
    const [was, set] = [PINNED, AUTO].map((own) => Object.fromEntries([['__proto__', own]])) as [
      Record<string, ViewFlags>,
      Record<string, ViewFlags>,
    ]
    expect(Object.entries(undoneFlags({ was, set, now: set }) ?? {})).toEqual([['__proto__', PINNED]])
  })
})

describe('withLegDisplay', () => {
  it('records one λ view’s display without touching the others', () => {
    const a = { layout: 'code' as const, vars: 'names' as const, map: 'icicle' as const }
    const b = { layout: 'outline' as const, vars: 'debruijn' as const, map: 'minimap' as const }
    const tmDisplay = { 'tm-0': { level: 'local' as const, edges: 'chips' as const } }
    const ws = { ...fourViewWorkspace(), display: { 'lambda-0': a }, tmDisplay }
    const next = withLegDisplay(ws, 'lambda', 'pane-1', b)
    expect(next.display).toEqual({ 'lambda-0': a, 'pane-1': b })
    expect(next.tmDisplay).toEqual(tmDisplay)
    expect(legDisplayOf(next, 'lambda', 'pane-1')).toEqual(b)
    expect(legDisplayOf(ws, 'lambda', 'pane-1'), 'the workspace it was given is left as it was').toBeUndefined()
  })

  it('records one TM view’s display without touching the others', () => {
    const program = { level: 'program' as const, edges: 'arcs' as const }
    const local = { level: 'local' as const, edges: 'chips' as const }
    const display = { 'lambda-0': { layout: 'outline' as const, vars: 'names' as const, map: 'icicle' as const } }
    const ws = { ...fourViewWorkspace(), display, tmDisplay: { 'tm-0': program } }
    const next = withLegDisplay(ws, 'tm', 'pane-1', local)
    expect(next.tmDisplay).toEqual({ 'tm-0': program, 'pane-1': local })
    expect(next.display).toEqual(display)
    expect(legDisplayOf(next, 'tm', 'pane-1')).toEqual(local)
    expect(legDisplayOf(ws, 'tm', 'pane-1'), 'the workspace it was given is left as it was').toBeUndefined()
  })
})

/** Walks the table, so an entry added to it is held to both without this file changing. */
describe('every entry of LEG_DISPLAY', () => {
  const legs = Object.keys(LEG_DISPLAY) as DisplayLeg[]

  it.each(legs)('stores the settings of a live %s view and reads them back', (leg) => {
    const { fallback } = LEG_DISPLAY[leg]
    const ws = withLegDisplay(fourViewWorkspace(), leg, 'lambda-0', fallback)
    const back = parseWorkspace(serializeWorkspace(ws))
    if (back === null) throw new Error('the written workspace was refused')
    expect(legDisplayOf(back, leg, 'lambda-0')).toEqual(fallback)
  })

  it.each(legs)('drops the %s settings of a pruned view and keeps those of the others', (leg) => {
    const { fallback } = LEG_DISPLAY[leg]
    const ws = withLegDisplay(withLegDisplay(fourViewWorkspace(), leg, 'tm-0', fallback), leg, 'pane-9', fallback)
    const kept = withLegDisplaysKept(ws, (leaf) => leaf !== 'pane-9')
    expect(legDisplayOf(kept, leg, 'pane-9')).toBeUndefined()
    expect(legDisplayOf(kept, leg, 'tm-0')).toEqual(fallback)
    expect(legDisplayOf(ws, leg, 'pane-9'), 'the workspace it was given is left as it was').toEqual(fallback)
  })

  /** A view whose id is `__proto__` beside `lambda-0`, both live and both holding `leg`'s setting. */
  const protoViewWorkspace = (leg: DisplayLeg) => {
    const { fallback } = LEG_DISPLAY[leg]
    const tree: LayoutNode = {
      kind: 'split',
      dir: 'row',
      sizes: [0.5, 0.5],
      children: [
        { kind: 'leaf', id: '__proto__', pane: 'lambda' },
        { kind: 'leaf', id: 'lambda-0', pane: 'lambda' },
      ],
    }
    const ws = { ...fourViewWorkspace(), tree }
    return withLegDisplay(withLegDisplay(ws, leg, '__proto__', fallback), leg, 'lambda-0', fallback)
  }

  it.each(legs)('stores no key for a live %s view whose id is __proto__, and its sibling’s setting', (leg) => {
    const { field, fallback } = LEG_DISPLAY[leg]
    const ws = protoViewWorkspace(leg)
    expect(Object.hasOwn(ws[field], '__proto__'), 'the view holds a setting to leave out').toBe(true)
    const stored = JSON.parse(serializeWorkspace(ws))[field]
    expect(Object.hasOwn(stored, '__proto__'), 'no key is written for that id').toBe(false)
    expect(stored, 'the sibling stores as ever').toEqual({ 'lambda-0': fallback })
  })

  it.each(legs)('keeps the %s setting of a view whose id is __proto__ through a prune, which stores nothing', (leg) => {
    const { field, fallback } = LEG_DISPLAY[leg]
    const kept = withLegDisplaysKept(protoViewWorkspace(leg), () => true)
    expect(Object.hasOwn(kept[field], '__proto__'), 'the open view keeps its setting').toBe(true)
    expect(legDisplayOf(kept, leg, '__proto__')).toEqual(fallback)
  })
})

/** Members of every object, which a workspace written by hand can name a view as. */
describe.each(['constructor', 'toString', '__proto__'])('a view named %s', (leaf) => {
  it('has no entry in a record that holds none for it, and its own where one does', () => {
    expect(ownOf({ 'tm-0': 1 }, leaf)).toBeUndefined()
    expect(ownOf(Object.fromEntries([[leaf, 1]]), leaf)).toBe(1)
  })

  it.each(Object.keys(LEG_DISPLAY) as DisplayLeg[])('has no %s setting until one is recorded', (leg) => {
    const ws = defaultWorkspace('wide')
    expect(legDisplayOf(ws, leg, leaf)).toBeUndefined()
    const { fallback } = LEG_DISPLAY[leg]
    expect(legDisplayOf(withLegDisplay(ws, leg, leaf, fallback), leg, leaf)).toEqual(fallback)
  })

  it('has its panels and their sizes back once stored', () => {
    const tree: LayoutNode = { kind: 'leaf', id: leaf, pane: 'tm' }
    const panels = withPanel({}, leaf, 'rules', false)
    const panelSizes = withPanelSizes({}, leaf, { diagram: 2 })
    const back = parseWorkspace(
      serializeWorkspace({ ...defaultWorkspace('wide'), tree, focused: leaf, panels, panelSizes }),
    )
    if (back === null) throw new Error('the stored workspace was refused')
    expect(Object.entries(back.panels)).toEqual([[leaf, { rules: false }]])
    expect(Object.entries(back.panelSizes)).toEqual([[leaf, { diagram: 2 }]])
  })
})

describe('withPanel', () => {
  it('records one panel of one view without touching the others', () => {
    const next = withPanel({ 'tm-0': { rules: false } }, 'pane-1', 'rules', true)
    expect(next).toEqual({ 'tm-0': { rules: false }, 'pane-1': { rules: true } })
  })
})

describe('withPanelSizes', () => {
  it('records one view’s shares without touching the others, and leaves out a view that holds none', () => {
    const next = withPanelSizes({ 'tm-0': { rules: 2.5 } }, 'pane-1', { term: 1.5, map: 0.5 })
    expect(next).toEqual({ 'tm-0': { rules: 2.5 }, 'pane-1': { term: 1.5, map: 0.5 } })
    expect(withPanelSizes(next, 'pane-1', { term: 2 })).toEqual({ 'tm-0': { rules: 2.5 }, 'pane-1': { term: 2 } })
    expect(withPanelSizes(next, 'tm-0', {})).toEqual({ 'pane-1': { term: 1.5, map: 0.5 } })
    expect(withPanelSizes({}, 'tm-0', {})).toEqual({})
  })
})

describe('defaultWorkspace', () => {
  it('is the source beside the TM view, Explorer, speed 8, focused on the TM view, nothing remembered', () => {
    const ws = defaultWorkspace('wide')
    expect(ws.tree).toEqual(defaultLayout('wide'))
    expect(leaves(ws.tree).map((l) => l.id)).toEqual(['source', 'tm-0'])
    expect(ws.switches).toEqual(PRESETS.explorer)
    expect(ws.speed).toBe(8)
    expect(ws.focused).toBe('tm-0')
    expect(ws.inspector).toBe(true)
    expect(ws.arrangements).toEqual({})
  })

  it('puts the two views one above the other for a tall area', () => {
    expect(defaultWorkspace('tall').tree).toEqual(defaultLayout('tall'))
  })
})

describe('the remembered arrangements', () => {
  const PAIR = defaultLayout('wide')
  const base = (): Record<string, unknown> => ({
    version: 2,
    tree: FOUR,
    switches: PRESETS.explorer,
    speed: 8,
    focused: 'lambda-0',
    panels: {},
  })
  const parsed = (arrangements: unknown) => parseWorkspace(JSON.stringify({ ...base(), arrangements }))

  it('reads a workspace stored before them as remembering nothing', () => {
    expect(parseWorkspace(JSON.stringify(base()))?.arrangements).toEqual({})
    expect(parseWorkspace(serializeLayout(SPLIT))?.arrangements).toEqual({})
  })

  it('writes no field while nothing is remembered, and the trees by key once something is', () => {
    const empty = fourViewWorkspace()
    expect('arrangements' in JSON.parse(serializeWorkspace(empty))).toBe(false)
    const held = { ...empty, arrangements: { 'source+tm': PAIR } }
    expect(JSON.parse(serializeWorkspace(held)).arrangements).toEqual({ 'source+tm': PAIR })
    expect(parseWorkspace(serializeWorkspace(held))).toEqual(held)
  })

  it('takes a tree under its own combination’s key', () => {
    expect(parsed({ 'source+tm': PAIR })?.arrangements).toEqual({ 'source+tm': PAIR })
    expect(parsed({})?.arrangements).toEqual({})
  })

  /**
   * **A RECORD STORED BEFORE LLVM MOVED BETWEEN CLIF AND ASM IN THE HEADER OPENS AS IT WAS STORED.** A key is spelled
   * in `KIND_ORDER`, where asm comes before llvm, and the header's order is free to differ. Written out and not built
   * with `serializeWorkspace`, since a record built by the code under test would follow any change to how a key is
   * spelled, and the record a returning visitor's browser holds cannot.
   *
   * **`clif+asm+llvm` HOLDS THE DEFAULT A WIDE AREA GAVE THAT COMBINATION BEFORE A FRESH GRID PUT LLVM BEFORE
   * ASM**: asm over llvm beside the clif view. Remembered, it is a stored tree like any other, and comes back with asm first.
   */
  it('reads a record stored with asm+llvm keys back as stored: its tree, each remembered tree and their order', () => {
    const leaf = (id: string, pane: string) => ({ kind: 'leaf', id, pane })
    const split = (dir: string, sizes: number[], children: unknown[]) => ({ kind: 'split', dir, sizes, children })
    const tree = split('row', [0.3, 0.7], [leaf('source', 'source'), leaf('tm-0', 'tm')])
    const arrangements = {
      'asm+llvm': split('row', [0.25, 0.75], [leaf('asm-0', 'asm'), leaf('llvm-0', 'llvm')]),
      'source+clif+asm+llvm': split(
        'row',
        [0.4, 0.6],
        [
          leaf('source', 'source'),
          split('column', [0.2, 0.3, 0.5], [leaf('llvm-0', 'llvm'), leaf('clif-0', 'clif'), leaf('asm-0', 'asm')]),
        ],
      ),
      'source+asm': split('column', [0.6, 0.4], [leaf('source', 'source'), leaf('asm-0', 'asm')]),
      'clif+asm+llvm': split(
        'row',
        [0.5, 0.5],
        [leaf('clif-0', 'clif'), split('column', [0.5, 0.5], [leaf('asm-0', 'asm'), leaf('llvm-0', 'llvm')])],
      ),
    }
    const raw =
      '{"version":2,"tree":' +
      JSON.stringify(tree) +
      ',"switches":{"steps":"view","views":"tiles","readout":"strip"},"speed":8,"focused":"tm-0","panels":{},' +
      '"inspector":true,"display":{},"tmDisplay":{},"arrangements":' +
      JSON.stringify(arrangements) +
      '}'
    const ws = parseWorkspace(raw)
    expect(ws?.tree).toEqual(tree)
    expect(ws?.arrangements).toEqual(arrangements)
    expect(Object.keys(ws?.arrangements ?? {})).toEqual([
      'asm+llvm',
      'source+clif+asm+llvm',
      'source+asm',
      'clif+asm+llvm',
    ])
    // AND WRITTEN BACK UNDER THE SAME KEYS, IN THE SAME ORDER: a write that respelled a key would lose its tree.
    const written = JSON.parse(serializeWorkspace(ws as NonNullable<typeof ws>))
    expect(written.tree).toEqual(tree)
    expect(Object.keys(written.arrangements)).toEqual([
      'asm+llvm',
      'source+clif+asm+llvm',
      'source+asm',
      'clif+asm+llvm',
    ])
    expect(written.arrangements).toEqual(arrangements)
  })

  const one = (id: string): LayoutNode => ({ kind: 'leaf', id, pane: 'lambda' })
  it.each([
    ['a list', [PAIR]],
    ['a string', 'source+tm'],
    ['null', null],
    ['a key that is no combination', { 'source+lisp': PAIR }],
    ['a key out of KIND_ORDER', { 'tm+source': PAIR }],
    // THE HEADER'S ORDER IS NO KEY'S: the header has llvm before asm, and a key spells asm first.
    [
      'llvm before asm in a key',
      {
        'llvm+asm': {
          kind: 'split',
          dir: 'row',
          sizes: [0.5, 0.5],
          children: [
            { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
            { kind: 'leaf', id: 'asm-0', pane: 'asm' },
          ],
        },
      },
    ],
    ['a tree under another combination’s key', { 'source+lambda': PAIR }],
    ['an entry under the key of the tree on screen', { [treeKey(FOUR)]: FOUR }],
    ['a tree parseTree refuses', { 'source+tm': { kind: 'split', dir: 'row', children: [PAIR], sizes: [1] } }],
    ['a value that is no tree', { 'source+tm': 'row' }],
  ])('refuses %s', (_what, arrangements) => {
    expect(parsed(arrangements)).toBeNull()
  })

  it('bounds the views of every tree together at 64, where each tree alone may hold 64', () => {
    const numbered = (count: number): string[] => Array.from({ length: count }, (_, i) => `pane-${i + 1}`)
    const row = (ids: string[]): LayoutNode => ({
      kind: 'split',
      dir: 'row',
      sizes: ids.map(() => 1 / ids.length),
      children: ids.map(one),
    })
    // 4 on screen and 60 remembered is 64; 61 remembered is 65, in a tree `parseTree` takes alone.
    expect(parsed({ lambda: row(numbered(60)) })).not.toBeNull()
    expect(parsed({ lambda: row(numbered(61)) })).toBeNull()
    // AN ID TWO TREES HOLD IS ONE VIEW: 61 remembered leaves, one of them the λ view on screen, is 64 views.
    expect(parsed({ lambda: row(['lambda-0', ...numbered(60)]) })).not.toBeNull()
  })

  it('keeps the panel state and the display of a view only a remembered tree holds, and refuses one no tree holds', () => {
    const stored = {
      ...base(),
      tree: PAIR,
      focused: 'tm-0',
      arrangements: { [treeKey(FOUR)]: FOUR },
      panels: { 'lambda-0': { map: false } },
      panelSizes: { 'lambda-0': { term: 1.5, map: 0.5 } },
      display: { 'lambda-0': { layout: 'outline', vars: 'names', map: 'icicle' } },
      tmDisplay: { 'tm-0': { level: 'local', edges: 'chips' } },
    }
    const ws = parseWorkspace(JSON.stringify(stored))
    expect(ws?.panels).toEqual(stored.panels)
    expect(ws?.panelSizes).toEqual(stored.panelSizes)
    expect(ws?.display).toEqual(stored.display)
    if (ws === null || ws === undefined) throw new Error('unreachable')
    expect(JSON.parse(serializeWorkspace(ws)).panels).toEqual(stored.panels)
    expect(JSON.parse(serializeWorkspace(ws)).panelSizes).toEqual(stored.panelSizes)
    expect(JSON.parse(serializeWorkspace(ws)).display).toEqual(stored.display)
    expect(parseWorkspace(JSON.stringify({ ...stored, panels: { 'pane-9': { map: false } } }))).toBeNull()
    expect(parseWorkspace(JSON.stringify({ ...stored, panelSizes: { 'pane-9': { map: 1 } } }))).toBeNull()
  })

  /**
   * The case above stores a TM display too, for `tm-0`, which its tree on screen holds. Here the TM view is in the
   * remembered arrangement alone, so this is the one case in which the bound on a TM display's leaf is every live
   * view and not the views on screen, on the way in and on the way out.
   */
  it('keeps the TM display of a view only a remembered tree holds, and refuses one no tree holds', () => {
    const onScreen = defaultArrangement(['source', 'lambda'], 'wide')
    expect(
      leaves(onScreen).map((l) => l.id),
      'precondition: the tree on screen has no TM view',
    ).toEqual(['source', 'lambda-0'])
    const stored = {
      ...base(),
      tree: onScreen,
      arrangements: { [treeKey(FOUR)]: FOUR },
      tmDisplay: { 'tm-0': { level: 'local', edges: 'chips' } },
    }
    const ws = parseWorkspace(JSON.stringify(stored))
    if (ws === null) throw new Error('a TM display for a view a remembered tree holds was refused')
    expect(ws.tmDisplay).toEqual(stored.tmDisplay)
    expect(JSON.parse(serializeWorkspace(ws)).tmDisplay, 'the write dropped it').toEqual(stored.tmDisplay)
    expect(parseWorkspace(serializeWorkspace(ws))).toEqual(ws)
    const unheld = { ...stored, tmDisplay: { 'pane-9': { level: 'local', edges: 'chips' } } }
    expect(parseWorkspace(JSON.stringify(unheld))).toBeNull()
  })

  it('holds the focus to the tree on screen: a view only a remembered tree holds is refused, and not written', () => {
    const stored = { ...base(), tree: PAIR, focused: 'lambda-0', arrangements: { [treeKey(FOUR)]: FOUR } }
    expect(parseWorkspace(JSON.stringify(stored))).toBeNull()
    const ws = { ...defaultWorkspace('wide'), focused: 'lambda-0', arrangements: { [treeKey(FOUR)]: FOUR } }
    expect(JSON.parse(serializeWorkspace(ws)).focused).toBe('tm-0')
  })
})
