import type { Leg, LegFrame, RunReply, RunRequest } from '../../src/protocol'
import type { ClientPort } from '../../src/session-client'
import { SessionClient } from '../../src/session-client'
import type { PaneSlot, PaneView, Session } from '../../src/sessions'
import type { LambdaState } from '../../src/types'

/** A client's `onSupersede` where there are no panes to repaint. */
export const noRepaint = (): void => undefined

/** A `ClientPort` with no thread behind it — `Session` needs a client and nothing here posts. */
export function fakeClient(): SessionClient {
  const port: ClientPort = {
    postMessage: (_m: RunRequest) => undefined,
    addEventListener: (_t: 'message', _h: (e: { data: RunReply }) => void) => undefined,
  }
  return new SessionClient(port, () => undefined, noRepaint)
}

/** A λ frame whose only distinguishing feature is its text — which is the whole discriminator here. */
export const lambdaFrame = (text: string, step = 0): LambdaState => ({
  text,
  spans: new Uint8Array(),
  cut: null,
  step,
  redex_span: null,
  owner: 'None',
})

/**
 * A `ClientPort` with no thread behind it.
 *
 * THE WHOLE POINT OF `ClientPort` BEING STRUCTURAL (`session-client.ts`), one type up: a client's generations and
 * replies need no worker to exercise.
 */
export type FakePort = ClientPort & { sent: RunRequest[]; deliver: (r: RunReply) => void }

export function fakePort(): FakePort {
  let handler: ((e: { data: RunReply }) => void) | null = null
  const p: FakePort = {
    sent: [],
    postMessage: (m: RunRequest) => p.sent.push(m),
    addEventListener: (_t: 'message', h: (e: { data: RunReply }) => void) => {
      handler = h
    },
    deliver: (r: RunReply) => handler?.({ data: r }),
  }
  return p
}

/** A `no-session` reply to the run `gen`, with no diagnostics. */
export const noSessionReply = (gen: number): RunReply => ({ kind: 'no-session', gen, diagnostics: [] })

/** `draw.ts`'s per-pane loop, for one slot: resolve once, then paint from what was resolved. */
export const paint = <K extends Leg>(session: Session, slot: PaneSlot<K>, pane: PaneView<LegFrame[K]>) =>
  slot.render(session, pane, slot.resolve(session))
