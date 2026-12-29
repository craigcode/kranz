// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const waitForBridge = vi.hoisted(() => vi.fn())

class StubContainer {
  constructor(readonly props: Record<string, unknown>) {}
}

vi.mock('@evenrealities/even_hub_sdk', () => ({
  waitForEvenAppBridge: waitForBridge,
  CreateStartUpPageContainer: StubContainer,
  RebuildPageContainer: StubContainer,
  TextContainerProperty: StubContainer,
  TextContainerUpgrade: StubContainer,
  OsEventTypeList: {
    CLICK_EVENT: 0,
    SCROLL_TOP_EVENT: 1,
    SCROLL_BOTTOM_EVENT: 2,
    DOUBLE_CLICK_EVENT: 3,
    SYSTEM_EXIT_EVENT: 4,
    ABNORMAL_EXIT_EVENT: 5,
  },
}))

function createMockBridge(overrides: Partial<{
  createStartUpPageContainer: () => Promise<number>
  rebuildPageContainer: () => Promise<boolean>
  textContainerUpgrade: () => Promise<boolean>
}> = {}) {
  return {
    createStartUpPageContainer: vi.fn(overrides.createStartUpPageContainer ?? (async () => 0)),
    rebuildPageContainer: vi.fn(overrides.rebuildPageContainer ?? (async () => true)),
    textContainerUpgrade: vi.fn(overrides.textContainerUpgrade ?? (async () => true)),
    onEvenHubEvent: vi.fn(() => () => undefined),
    shutDownPageContainer: vi.fn(async () => true),
  }
}

beforeEach(() => {
  vi.resetModules()
  waitForBridge.mockReset()
  sessionStorage.clear()
  document.body.innerHTML = '<div id="app"></div>'
})

afterEach(() => {
  sessionStorage.clear()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

it('prevents native token submission while the bridge is pending and after it fails', async () => {
  const { mutationToken } = await import('./api')
  let fail!: (error: Error) => void
  waitForBridge.mockReturnValue(new Promise((_, reject) => { fail = reject }))
  const startup = import('./main')
  await vi.waitFor(() => expect(waitForBridge).toHaveBeenCalledOnce())

  const form = document.querySelector<HTMLFormElement>('#token-form')!
  const input = document.querySelector<HTMLInputElement>('#token')!
  const initialUrl = window.location.href
  function checkLockedForm() {
    expect(input.disabled).toBe(true)
    expect(input.hasAttribute('name')).toBe(false)
    expect(form.querySelector('button')?.disabled).toBe(true)
    input.value = 'synthetic-secret'
    expect(Array.from(new FormData(form))).toEqual([])
    const submit = new SubmitEvent('submit', { cancelable: true })
    form.dispatchEvent(submit)
    expect(submit.defaultPrevented).toBe(true)
    expect(window.location.href).toBe(initialUrl)
    expect(mutationToken()).toBeNull()
  }
  checkLockedForm()
  fail(new Error('bridge failed'))
  await expect(startup).rejects.toThrow('bridge failed')
  checkLockedForm()
})

it('retries once with a freshly submitted token when controller.refresh is already busy', async () => {
  const { mutationToken, setMutationToken } = await import('./api')
  const bridge = createMockBridge()
  waitForBridge.mockResolvedValue(bridge)
  setMutationToken('old-token')

  let resolveFirstRepos!: (res: Response) => void
  const fetchMock = vi.fn<typeof fetch>()
    .mockImplementationOnce(() => new Promise((resolve) => { resolveFirstRepos = resolve }))
    .mockImplementation((input, init) => {
      const url = String(input)
      expect(new Headers(init?.headers).get('x-kranz-token')).toBe('fresh-token')
      const body = url === '/api/repos'
        ? JSON.stringify([{ id: 'kranz', displayName: 'Kranz', pinned: true, isDefault: true, status: 'healthy' }])
        : url === '/api/repos/kranz/missions'
          ? JSON.stringify([{ id: 'm-1', goal: 'Ship audit fixes', status: 'running' }])
          : JSON.stringify({ mission: { id: 'm-1', goal: 'Ship audit fixes', status: 'running' } })
      return Promise.resolve(new Response(body, {
        status: 200,
        headers: { 'content-type': 'application/json' },
      }))
    })
  vi.stubGlobal('fetch', fetchMock)

  const startup = import('./main')
  await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1))
  expect(new Headers(fetchMock.mock.calls[0]?.[1]?.headers).get('x-kranz-token')).toBe('old-token')

  // Submit a fresh token while the initial refresh is still in flight.
  const form = document.querySelector<HTMLFormElement>('#token-form')!
  const input = document.querySelector<HTMLInputElement>('#token')!
  input.value = 'fresh-token'
  form.dispatchEvent(new SubmitEvent('submit', { cancelable: true }))
  expect(mutationToken()).toBe('fresh-token')

  // Complete the in-flight request with 401; the queued retry must run once with fresh-token.
  resolveFirstRepos(new Response('{"error":"invalid token"}', {
    status: 401,
    statusText: 'Unauthorized',
    headers: { 'content-type': 'application/json' },
  }))

  await startup
  await vi.waitFor(() =>
    expect(document.querySelector('#mirror')?.textContent).toContain('Ship audit fixes'),
  )
  expect(mutationToken()).toBe('fresh-token')
  expect(fetchMock).toHaveBeenCalledTimes(4)
})

it('catches loadMissions failures on refresh click and token submit without unhandled rejections', async () => {
  let upgradeResult = true
  const bridge = createMockBridge({
    textContainerUpgrade: async () => upgradeResult,
  })
  waitForBridge.mockResolvedValue(bridge)
  const consoleError = vi.spyOn(console, 'error').mockImplementation(() => undefined)
  const unhandled: unknown[] = []
  const onUnhandled = (reason: unknown) => { unhandled.push(reason) }
  process.on('unhandledRejection', onUnhandled)

  try {
    await import('./main')
    upgradeResult = false

    document.querySelector<HTMLButtonElement>('#refresh')!.click()
    await vi.waitFor(() => expect(consoleError).toHaveBeenCalledTimes(1))
    expect(document.querySelector('#mirror')?.textContent).toContain('Glasses display update failed')

    const form = document.querySelector<HTMLFormElement>('#token-form')!
    const input = document.querySelector<HTMLInputElement>('#token')!
    input.value = 'another-token'
    form.dispatchEvent(new SubmitEvent('submit', { cancelable: true }))
    await vi.waitFor(() => expect(consoleError).toHaveBeenCalledTimes(2))

    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(unhandled).toEqual([])
  } finally {
    process.off('unhandledRejection', onUnhandled)
  }
})
