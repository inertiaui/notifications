<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3'
import { NotificationCenter, Toaster } from '@inertiaui/notifications-vue'
import { ref } from 'vue'

import { postSession } from './session'

const page = usePage()
const signingOut = ref(false)
const failed = ref(false)

async function signOut() {
    signingOut.value = true
    failed.value = false
    try {
        await postSession('/logout')
        router.visit('/', {
            replace: true,
            onFinish: () => {
                signingOut.value = false
            },
        })
    } catch {
        failed.value = true
        signingOut.value = false
    }
}
</script>

<template>
    <header class="border-b border-slate-200 bg-white">
        <nav class="mx-auto flex max-w-3xl flex-wrap items-center gap-5 px-5 py-3" aria-label="Main navigation">
            <Link href="/" class="mr-auto font-semibold tracking-tight text-slate-900">Inertia Notifications for Laravel Rust</Link>
            <template v-if="page.props.inertiauiInbox">
                <Link href="/notifications" class="text-sm font-medium hover:underline">Inbox</Link>
                <NotificationCenter href="/notifications" />
                <button class="text-sm hover:underline disabled:opacity-50" :disabled="signingOut" @click="signOut">Sign out</button>
            </template>
        </nav>
    </header>
    <main class="mx-auto max-w-3xl space-y-6 px-5 py-10">
        <p v-if="failed" role="alert" class="text-red-700">Could not sign out. Please try again.</p>
        <slot />
    </main>
    <Toaster />
</template>
