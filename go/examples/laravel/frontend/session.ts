import { http } from '@inertiajs/vue3'

/** These session routes return empty HTTP responses. The Inertia client supplies the CSRF cookie header. */
export async function postSession(url: '/register' | '/login' | '/logout', data?: { email: string; password: string }) {
    return http.getClient().request({
        method: 'post',
        url,
        data,
        headers: { Accept: 'application/json' },
    })
}
