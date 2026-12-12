// @vitest-environment jsdom
import { expect, it, vi } from 'vitest'
import { mutationToken } from './api'

const waitForBridge = vi.hoisted(() => vi.fn())
vi.mock('@evenrealities/even_hub_sdk', () => ({ waitForEvenAppBridge: waitForBridge }))

it('prevents native token submission while the bridge is pending and after it fails', async () => {
  document.body.innerHTML = '<div id="app"></div>'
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
