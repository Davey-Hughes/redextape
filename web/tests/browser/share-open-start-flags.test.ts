import { beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { PROGRAM_STORAGE_KEY, SETTINGS_IN_FLAGS, serializeProgramBesideFlags } from '../../src/program-store'
import { encodeLink, type SharePayload } from '../../src/share-link'
import { serializeWorkspace } from '../../src/workspace'
import { mount } from './examples-fixture'
import {
  encodingShown,
  fourViewWorkspace,
  lineOf,
  noticeText,
  segments,
  stateIdle,
  stepTextOf,
  until,
  widthShown,
} from './harness'

/**
 * **A LINK WITH ITS VIEWS' FLAGS, OPENED AT START-UP**, whole and alone, over a stored page whose TM view is at neither
 * the default line nor the encoding every such link has. `share-open-flags.test.ts` pastes the same. **EACH CASE MOUNTS
 * THE PAGE, SO NONE PASTES A LINK**: the page mounted first would hear it too.
 */

const STORED_LINE = '--encoding binary --field-width 16'
const UNARY = '--encoding unary'
const withTmAt = (line: string): string =>
  serializeWorkspace({ ...fourViewWorkspace(), flags: { 'tm-0': { kind: 'tm', line } } })

/** Mount the page on a link of `payload`, and wait until it has run a program that comes to `value`. */
async function startOn(payload: Omit<SharePayload, keyof typeof SETTINGS_IN_FLAGS | 'language'>, value: number) {
  const link = await encodeLink({ ...SETTINGS_IN_FLAGS, language: 'redextape', ...payload })
  history.replaceState(null, '', `${location.pathname}${location.search}${link}`)
  const view = await mount()
  await until(() => stateIdle() && (segments()[2] ?? '').startsWith(`TM ${value} · `), 'the link’s run')
  expect(view.state.doc.toString()).toBe(payload.program)
  expect(location.hash).toBe('')
}

beforeAll(() => page.viewport(1600, 1200))

beforeEach(() => {
  localStorage.setItem(PROGRAM_STORAGE_KEY, serializeProgramBesideFlags({ text: 'let x = 2; x + 3' }))
  localStorage.setItem(LAYOUT_STORAGE_KEY, withTmAt(STORED_LINE))
})

describe('a link with its views’ flags at start-up', () => {
  it('opens each view at its flags and at its step', async () => {
    await startOn({ program: 'let c = 5; c + 6', workspace: withTmAt(UNARY), positions: { tm: 3 } }, 11)
    expect(noticeText()).toBe('opened a shared link')
    expect(encodingShown()).toBe('unary')
    expect(lineOf()).toBe(UNARY)
    await until(() => /^step 3\b/.test(stepTextOf('tm-0')), 'the link’s step')
  })

  it('leaves the stored flags as they are where its program opens alone', async () => {
    await startOn({ program: 'let e = 7; e + 8', workspace: '{}', positions: { tm: 3 } }, 15)
    expect(noticeText()).toBe(
      "opened a shared link's program — its workspace, compile flags and step positions were left out",
    )
    expect([encodingShown(), widthShown()]).toEqual(['binary', '16'])
    expect(lineOf()).toBe(STORED_LINE)
  })
})
