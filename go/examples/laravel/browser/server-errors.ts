import { existsSync, readdirSync, readFileSync } from 'node:fs'

// The example app writes its warnings and errors to storage/logs, including those of work that runs after
// the response, such as a broadcast. A page can look right while that work fails.
export default function serverErrors() {
    const logs = new URL('../storage/logs/', import.meta.url)
    const logged = existsSync(logs) ? readdirSync(logs).map((file) => readFileSync(new URL(file, logs), 'utf8')) : []
    if (logged.join('').trim()) {
        throw new Error(`The example app logged warnings or errors:\n${logged.join('')}`)
    }
}
