import type { EditorView } from '@codemirror/view'
import { expect, onTestFinished } from 'vitest'
import { userEvent } from 'vitest/browser'
import { ASM_COPY } from '../../src/asm-view'
import { FIRST_LOAD } from '../../src/examples'
import { LAYOUT_STORAGE_KEY, splitLeaf } from '../../src/layout'
import { PROGRAM_STORAGE_KEY, serializeProgramBesideFlags } from '../../src/program-store'
import { decodeLink } from '../../src/share-link'
import { acceptsLine, type FlagKind } from '../../src/view-flags'
import { serializeWorkspace, type ViewFlags, type Workspace } from '../../src/workspace'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import { mount } from './examples-fixture'
import {
  controlIn,
  fourViews,
  fourViewWorkspace,
  host,
  moreOf,
  mounted,
  noticeText,
  paneByLeaf,
  segments,
  shareButton,
  shareLinkField,
  shareMenu,
  sourceBeside,
  stepTextOf,
  undoButton,
  until,
  viewMenu,
} from './harness'

/**
 * What the files share whose views are at lines of their own.
 *
 * This file is not collected as a test — the browser project's `include` covers only files whose names end in
 * `.test.ts`, and this one does not.
 */

export type Lines = Readonly<Record<string, readonly [kind: FlagKind, line: string]>>
const flagsOfLines = (lines: Lines): Record<string, ViewFlags> =>
  Object.fromEntries(Object.entries(lines).map(([leaf, [kind, line]]) => [leaf, { kind, line }]))

/** The page loaded on `FIRST_LOAD` beside a workspace of four views changed by `own`, its views at `lines`. */
export async function open(lines: Lines, own: Partial<Workspace> = {}): Promise<EditorView> {
  localStorage.setItem(PROGRAM_STORAGE_KEY, serializeProgramBesideFlags({ text: FIRST_LOAD.text }))
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({ ...fourViewWorkspace(), ...own, flags: flagsOfLines(lines) }),
  )
  const view = await mount()
  await until(() => segments().length > 0, 'the results')
  return view
}

/** The four views' λ and TM views alone, which a hidden rxm view leaves on the page. */
export const NO_RXM = splitLeaf(sourceBeside('lambda-0', 'lambda'), 'lambda-0', 'row', 'tm-0', 'tm')

/** Close `leaf`'s view by its `✕`. */
export const closeView = async (leaf: string): Promise<void> => {
  host(leaf)?.querySelector<HTMLElement>('.view-close')?.click()
  await until(() => !mounted().includes(leaf), `the view ${leaf} closed`)
}
/** Close the TM view `tm-0`. */
export const closeTm = (): Promise<void> => closeView('tm-0')

/** The four views, the rxm view beside another, `pane-7`. */
export const TWO_RXM = splitLeaf(fourViews(), 'rxm-0', 'row', 'pane-7', 'rxm')

/** Four views whose TM view, `pane-7`, is not the `tm-0` that the default views have. */
export const ONE_TM = splitLeaf(
  splitLeaf(sourceBeside('rxm-0', 'rxm'), 'rxm-0', 'row', 'pane-7', 'tm'),
  'rxm-0',
  'column',
  'lambda-0',
  'lambda',
)

/** The source beside an rxm and a clif view. */
export const NO_TM = splitLeaf(sourceBeside('rxm-0', 'rxm'), 'rxm-0', 'row', 'clif-0', 'clif')

/** The source beside two clif views, `clif-0` and `pane-7`. */
export const TWO_CLIF = splitLeaf(sourceBeside('clif-0', 'clif'), 'clif-0', 'row', 'pane-7', 'clif')

/** The source beside two asm views, `asm-0` and `pane-7`. */
export const TWO_ASM = splitLeaf(sourceBeside('asm-0', 'asm'), 'asm-0', 'row', 'pane-7', 'asm')

/** The run of `FIRST_LOAD` as built and optimized, as a clif view's step line has it at its start. */
export const AS_BUILT = 'step 0 of 183'
export const OPTIMIZED = 'step 0 of 134'
/** The line of a clif or asm view at the optimized listing. */
export const SPEED = '--cranelift-opt speed'

/** The line of an asm view at the arm64 target. */
export const ARM64 = '--target arm64'
/** A step line at a run's start, once the run is recorded whole. */
export const AT_REST = /^step 0 of \d+$/
/** The step line of each of `leaves`' views. */
export const steps = (...leaves: string[]): string[] => leaves.map(stepTextOf)
/** `leaf`'s `⏵`, or its `⏭`, whose names change while they are on. */
export const playOf = (leaf: string) => paneByLeaf(leaf).querySelector('.controls .play') as HTMLButtonElement
export const toEndOf = (leaf: string) => paneByLeaf(leaf).querySelector('.controls .to-newest') as HTMLButtonElement
/** Press the notice's undo, and wait for the page to say what it put back. */
export const pressUndo = async (said = 'put back the program'): Promise<void> => {
  await userEvent.click(undoButton() as HTMLButtonElement)
  await until(() => noticeText() === said, 'the undo')
}
/** Press `leaf`'s `▶`. */
export const forward = (leaf: string) => controlIn(paneByLeaf(leaf), '▶')?.click()
/** The results line's entries for the rxm runs, and for the TM ones. */
export const rxmSegments = (): string[] => segments().filter((s) => s.startsWith('rxm'))
export const tmSegments = (): string[] => segments().filter((s) => s.startsWith('TM'))
/** A TM view's line at a width, and the entry of `FIRST_LOAD`'s run at it where it is the one TM run. */
export const UNARY = '--encoding unary --field-width 64'
export const UNARY_RUN = /^TM 15 · [\d,]+ transitions · width 64 \(pinned\)$/
/**
 * The TM runs that a page `ear` hears has asked for since `from`. **THE RESULTS LINE ALONE COULD NOT TELL**: it keeps
 * the last run's until a new one is built.
 */
export const tmAsked = (ear: { readonly heard: Parameters<typeof requestsOf>[0] }, from: number): string[] =>
  requestsOf(ear.heard.slice(from), 'ensure-leg').flatMap(({ want }) => (want.view === 'tm' ? [want.flags] : []))
/** The results line's entries for the asm runs. */
export const asmSegments = (): string[] => segments().filter((s) => s.startsWith('asm'))
/** How many rows `leaf`'s asm listing has. */
export const rowCountOf = (leaf: string) =>
  paneByLeaf(leaf).querySelector('.asm-listing')?.getAttribute('aria-rowcount') ?? null
/** What `leaf`'s asm view says over its listing, or `null`. */
export const noticeOf = (leaf: string) => paneByLeaf(leaf).querySelector('p.asm-notice')?.textContent ?? null
/** Whether `leaf`'s view shows its arm64 listing. */
export const onArm64 = (leaf: string): boolean => noticeOf(leaf) === ASM_COPY.arm64Notice

/** The run of `FIRST_LOAD` at `-O0` and at `-O2`, as an rxm view's step line has it at its start. */
export const O0 = 'step 0 of 84'
export const O2 = 'step 0 of 57'
/** The same two as an llvm view's step line has them, whose run counts lines of its module. */
export const LLVM_O0 = 'step 0 of 305'
export const LLVM_O2 = 'step 0 of 222'

/**
 * An ear on the page mounted next, for the case under way. **A CASE THAT HOLDS ITS PAGE'S REPLIES IN A FILE OF SEVERAL
 * MOUNTS NEEDS ONE OF ITS OWN**: an ear holds those of the first worker made since it began.
 */
export function hearMount(): ReturnType<typeof hearSessionWorkers> {
  const ear = hearSessionWorkers()
  onTestFinished(() => ear.restore())
  return ear
}

/** The flags box of `leaf`'s view. */
export const flagsInput = (leaf: string) => paneByLeaf(leaf).querySelector('.flags-box input') as HTMLInputElement
/** Type `line` over what `leaf`'s flags box holds, as a user does. */
export async function typeFlags(leaf: string, line: string): Promise<void> {
  await userEvent.click(flagsInput(leaf))
  await userEvent.keyboard(`{Control>}a{/Control}${line}`)
  expect(flagsInput(leaf).value, 'precondition: the entry is in the box').toBe(line)
}
/** Press `flag` in the optimization group of `leaf`'s `⋯`. */
export async function pressLevel(leaf: string, flag: string): Promise<void> {
  const pane = paneByLeaf(leaf)
  await userEvent.click(moreOf(pane))
  await userEvent.click(viewMenu(pane).querySelector(`button[aria-label="${flag}"]`) as HTMLElement)
  await userEvent.keyboard('{Escape}')
}

/** The fragment of a link made now. */
export async function fragmentMade(): Promise<string> {
  shareButton().click()
  await until(() => (shareLinkField()?.value ?? '') !== '', 'the link')
  const { value } = shareLinkField()
  shareMenu().hidePopover()
  shareLinkField().value = ''
  return value.slice(value.indexOf('#'))
}

/** What a link made now carries. */
export async function linkMade() {
  const link = await decodeLink(await fragmentMade(), [], [], acceptsLine)
  if (link.kind !== 'whole') throw new Error(`the share made a ${link.kind} link`)
  return link
}

/** The rxm steps in a link made now: that of the first rxm view's run, and those of the views at other runs. */
export async function rxmStepsLinked() {
  const { positions, steps } = await linkMade()
  return { rxm: positions.rxm, steps }
}
