import { forEachDiagnostic } from '@codemirror/lint'
import type { EditorView } from '@codemirror/view'
import { userEvent } from 'vitest/browser'
import { EXAMPLE_GROUPS, type Example } from '../../src/examples'
import type { LanguageId } from '../../src/lsp-protocol'
import { examplesButton, menuOf, moreOf, SHELL, segments, sourcePane, stateIdle, until } from './harness'

/**
 * The examples by id, for the files that test the examples menu, and what the files that test the program's language
 * share. It is kept out of `harness.ts`, which every browser file loads, because it imports `examples.ts` at run time.
 *
 * **AN ID REPEATS ACROSS THE LANGUAGES**, being the task, so each lookup takes a language, and is redextape's without
 * one.
 *
 * This file is not collected as a test — the browser project's `include` covers only files whose names end in
 * `.test.ts`, and this one does not.
 */

/** `language`'s example whose id is `id`. */
export const example = (id: string, language: LanguageId = 'redextape'): Example =>
  EXAMPLE_GROUPS.find((g) => g.language === language)?.examples.find((e) => e.id === id) as Example

/** `language`'s list in the examples menu, which holds one once it has been opened. */
export const exampleList = (language: LanguageId = 'redextape'): HTMLElement =>
  document.querySelector<HTMLElement>(`#examples-menu .example-list[data-language="${language}"]`) as HTMLElement

/** The menu's item for `language`'s example `id`. */
export const exampleItem = (id: string, language: LanguageId = 'redextape'): HTMLButtonElement =>
  exampleList(language).querySelector<HTMLButtonElement>(`button[data-example="${id}"]`) as HTMLButtonElement

/** The menu's choice of `language`, which it holds once it has been opened. */
export const languageChoice = (language: LanguageId): HTMLButtonElement =>
  document.querySelector<HTMLButtonElement>(
    `#examples-menu [role="radio"][data-value="${language}"]`,
  ) as HTMLButtonElement

/** Open `language`'s example `id` from the menu with the pointer, as a user does. */
export async function pickExample(id: string, language: LanguageId = 'redextape'): Promise<void> {
  await userEvent.click(examplesButton())
  await userEvent.click(languageChoice(language))
  await userEvent.click(exampleItem(id, language))
}

/** How long to wait for a compile whose TM runs to the app's cap, in one call that shows nothing until it returns. */
export const CAPPED_MS = 30_000

/** Wait for the compile under way to finish, its rxm leg at `value`; `ms` is `CAPPED_MS` where its TM may stop at the cap. */
export const runsTo = (value: string, ms?: number): Promise<void> =>
  until(() => stateIdle() && (segments()[1] ?? '').startsWith(`rxm ${value}`), `a compile that comes to ${value}`, ms)

/** The colour class the source editor draws `word` in where it first stands alone, `null` while it is uncoloured. */
export const colourOf = (word: string): string | null =>
  [...document.querySelectorAll('.cm-editor .cm-content [class*="tok-"]')].find((el) => el.textContent === word)
    ?.className ?? null

/** Whether the source view's `⋯` holds `format`, which it does for redextape alone. */
export const formatOffered = (): boolean => {
  const more = moreOf(sourcePane()) as HTMLButtonElement | null
  return more !== null && menuOf(more).querySelector('button.format-doc') !== null
}

let mounts = 0

/**
 * Mount the app on what storage and the address hold, as a load of the page does, and wait for its first compile.
 * **UNDER A QUERY OF ITS OWN**, since a module runs once a page. **A LINK IS PASTED BEFORE ANY SECOND MOUNT**: the app
 * mounted first goes on hearing `hashchange`, and takes the link from the one on the page.
 *
 * **A PAGE LEFT STAYS ALIVE, WORKERS AND ALL, UNTIL ITS FILE ENDS**, and a tab has room for some 120 WebAssembly
 * memories (`collect.ts`), which about 20 pages with asm views fill. Split a file before its cases mount that many.
 */
export async function mount(): Promise<EditorView> {
  const main = mounts === 0 ? '../../src/main' : `../../src/main?remount=${mounts}`
  mounts += 1
  document.body.innerHTML = SHELL
  const view: EditorView = await (await import(/* @vite-ignore */ main)).ready
  await until(stateIdle, 'the first compile')
  return view
}

/** The messages of the diagnostics drawn in `view`. */
export const messagesIn = (view: EditorView): string[] => {
  const out: string[] = []
  forEachDiagnostic(view.state, (d) => out.push(d.message))
  return out
}

/** The editor's own undo and redo, by their keys, in the editor that has the focus. */
export const undo = () => userEvent.keyboard('{Control>}z{/Control}')
export const redo = () => userEvent.keyboard('{Control>}y{/Control}')
