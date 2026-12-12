import { copyFile, readFile, writeFile } from 'node:fs/promises'

await copyFile('../../LICENSE', 'dist/LICENSE')
const starter = await readFile('NOTICE.md', 'utf8')
const sdkDir = 'node_modules/@evenrealities/even_hub_sdk'
const { name, version, minAppVersion } = JSON.parse(await readFile(`${sdkDir}/package.json`, 'utf8'))
const app = JSON.parse(await readFile('app.json', 'utf8'))
const { scripts } = JSON.parse(await readFile('package.json', 'utf8'))
if (app.min_sdk_version !== version || app.min_app_version !== minAppVersion ||
    !scripts.pack.endsWith(`--sdk-ver ${version}`)) {
  throw new Error(`Check app.json and the pack command against ${name} ${version} (Even App ${minAppVersion})`)
}
const sdk = await readFile(`${sdkDir}/LICENSE`, 'utf8')
await writeFile('dist/THIRD-PARTY-NOTICES.txt', `${starter}\n\n${name} ${version}\n\n${sdk}`)
