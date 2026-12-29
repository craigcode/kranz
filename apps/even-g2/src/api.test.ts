import { afterEach, describe, expect, it, vi } from 'vitest'
import { clearMutationToken, HttpKranzApi, mutationToken, setMutationToken } from './api'

afterEach(() => {
  clearMutationToken()
  vi.unstubAllGlobals()
})

describe('HttpKranzApi', () => {
  it('keeps mutation authority in a header and never in the URL', async () => {
    const storage = new Map<string, string>()
    vi.stubGlobal('sessionStorage', {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    })
    setMutationToken('secret token')
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input) => {
      const url = String(input)
      const body = url === '/api/repos'
        ? '[{"id":"kranz","displayName":"Kranz","pinned":true,"isDefault":false,"status":"healthy"}]'
        : '{"queued":true}'
      return Promise.resolve(
        new Response(body, {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }),
      )
    })
    const api = new HttpKranzApi(fetchMock)

    const grant = { command: 'api.github.com:443', kind: 'egress', requestSeq: 13 } as const
    await api.approveGrant('m/a', grant)

    expect(fetchMock).toHaveBeenCalledTimes(2)
    const [url, init] = fetchMock.mock.calls[1] ?? []
    expect(url).toBe('/api/repos/kranz/missions/m%2Fa/grant/approve')
    expect(String(url)).not.toContain('secret')
    expect(new Headers(init?.headers).get('x-kranz-token')).toBe('secret token')
    expect(JSON.parse(String(init?.body))).toEqual(grant)
    await api.denyGrant('m/a', grant, 'Denied')
    const [denyUrl, denyInit] = fetchMock.mock.calls[2] ?? []
    expect(denyUrl).toBe('/api/repos/kranz/missions/m%2Fa/grant/deny')
    expect(JSON.parse(String(denyInit?.body))).toEqual({ ...grant, reason: 'Denied' })
  })

  it('skips an unavailable default repository and scopes reads to a healthy project', async () => {
    vi.stubGlobal('sessionStorage', { getItem: () => null, setItem: () => undefined })
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input) => {
      const url = String(input)
      const body = url === '/api/repos'
        ? JSON.stringify([
            { id: 'gone', displayName: 'Gone', pinned: false, isDefault: true, status: 'unavailable' },
            { id: 'kranz', displayName: 'Kranz', pinned: true, isDefault: false, status: 'healthy' },
          ])
        : '[]'
      return Promise.resolve(
        new Response(body, { status: 200, headers: { 'content-type': 'application/json' } }),
      )
    })

    await new HttpKranzApi(fetchMock).listMissions()

    expect(fetchMock.mock.calls.map(([url]) => url)).toEqual([
      '/api/repos',
      '/api/repos/kranz/missions',
    ])
  })

  it('requires an explicit repo when several healthy projects are ambiguous', async () => {
    vi.stubGlobal('sessionStorage', { getItem: () => null, setItem: () => undefined })
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(
        JSON.stringify([
          { id: 'a', displayName: 'A', pinned: false, isDefault: false, status: 'healthy' },
          { id: 'b', displayName: 'B', pinned: false, isDefault: false, status: 'healthy' },
        ]),
        { status: 200, headers: { 'content-type': 'application/json' } },
      ),
    )

    await expect(new HttpKranzApi(fetchMock).listMissions()).rejects.toThrow(
      'Multiple healthy Kranz repositories',
    )
  })

  it('surfaces the server error body', async () => {
    vi.stubGlobal('sessionStorage', { getItem: () => null, setItem: () => undefined })
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response('{"error":"missing or invalid token"}', {
        status: 401,
        statusText: 'Unauthorized',
        headers: { 'content-type': 'application/json' },
      }),
    )

    await expect(new HttpKranzApi(fetchMock).listMissions()).rejects.toThrow(
      'missing or invalid token',
    )
  })

  it('retains and clears the submitted token in memory when sessionStorage throws', async () => {
    const blocked = () => {
      throw new Error('SecurityError: storage disabled')
    }
    vi.stubGlobal('sessionStorage', {
      getItem: blocked,
      setItem: blocked,
      removeItem: blocked,
    })

    setMutationToken('  mem-only-token  ')
    expect(mutationToken()).toBe('mem-only-token')

    const fetchMock = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(
        new Response('[{"id":"kranz","displayName":"Kranz","pinned":true,"isDefault":true,"status":"healthy"}]', {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }),
      )
      .mockResolvedValueOnce(
        new Response('[]', {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }),
      )
      .mockResolvedValueOnce(
        new Response('{"error":"token expired"}', {
          status: 401,
          statusText: 'Unauthorized',
          headers: { 'content-type': 'application/json' },
        }),
      )

    const api = new HttpKranzApi(fetchMock)
    await api.listMissions()
    expect(new Headers(fetchMock.mock.calls[0]?.[1]?.headers).get('x-kranz-token')).toBe(
      'mem-only-token',
    )

    await expect(api.listMissions()).rejects.toThrow('token expired')
    expect(mutationToken()).toBeNull()
  })

  it('does not clear a freshly submitted token when a stale in-flight request returns 401', async () => {
    vi.stubGlobal('sessionStorage', {
      getItem: () => null,
      setItem: () => undefined,
      removeItem: () => undefined,
    })
    setMutationToken('old-token')
    let resolveStale!: (response: Response) => void
    const fetchMock = vi.fn<typeof fetch>().mockReturnValueOnce(
      new Promise((resolve) => { resolveStale = resolve }),
    )
    const api = new HttpKranzApi(fetchMock)
    const pending = api.listMissions()

    setMutationToken('new-token')
    resolveStale(
      new Response('{"error":"invalid token"}', {
        status: 401,
        statusText: 'Unauthorized',
        headers: { 'content-type': 'application/json' },
      }),
    )

    await expect(pending).rejects.toThrow('invalid token')
    expect(mutationToken()).toBe('new-token')
  })
})
