<script setup lang="ts">
import { Head, Link, router, usePage } from '@inertiajs/vue3'
import { NotificationPreferences } from '@inertiaui/notifications-vue'
import { ref } from 'vue'

import Layout from './Layout.vue'
import { postSession } from './session'

defineOptions({ layout: Layout })

const page = usePage()
const email = ref('')
const password = ref('')
const registering = ref(false)
const busy = ref(false)
const sending = ref(false)
const error = ref('')

async function authenticate() {
    busy.value = true
    error.value = ''
    const credentials = { email: email.value.trim(), password: password.value }
    try {
        if (registering.value) await postSession('/register', credentials)
        await postSession('/login', credentials)
        password.value = ''
        router.reload({
            onFinish: () => {
                busy.value = false
            },
        })
    } catch {
        error.value = registering.value
            ? 'Could not create or sign in to this account. Try signing in if the email is already registered.'
            : 'Could not sign in. Check your email and password.'
        busy.value = false
    }
}

function sendNotification() {
    sending.value = true
    router.post(
        '/notify',
        {},
        {
            onFinish: () => {
                sending.value = false
            },
        },
    )
}
</script>

<template>
    <Head title="Home" />
    <template v-if="page.props.inertiauiInbox">
        <section class="space-y-4">
            <h1 class="text-3xl font-semibold tracking-tight">Notifications</h1>
            <p class="text-slate-600">Send yourself a demo notification, then open it in your inbox.</p>
            <div class="flex items-center gap-4">
                <button class="primary" :disabled="sending" @click="sendNotification">Send notification</button>
                <Link href="/notifications" class="text-sm font-medium underline">Open inbox</Link>
                <a href="/toast" class="text-sm font-medium underline">Flash a toast and reload</a>
            </div>
        </section>
        <section class="panel space-y-4">
            <h2 class="text-lg font-semibold">Notification preferences</h2>
            <NotificationPreferences />
        </section>
    </template>
    <section v-else class="panel max-w-md space-y-5">
        <h1 class="text-2xl font-semibold">{{ registering ? 'Create an account' : 'Sign in' }}</h1>
        <form class="space-y-4" @submit.prevent="authenticate">
            <label class="block text-sm font-medium">
                Email
                <input v-model="email" type="email" name="email" autocomplete="email" required class="field" />
            </label>
            <label class="block text-sm font-medium">
                Password
                <input
                    v-model="password"
                    type="password"
                    name="password"
                    :autocomplete="registering ? 'new-password' : 'current-password'"
                    minlength="8"
                    required
                    class="field"
                />
            </label>
            <p v-if="error" role="alert" class="text-sm text-red-700">{{ error }}</p>
            <button type="submit" class="primary" :disabled="busy">{{ registering ? 'Create account' : 'Sign in' }}</button>
        </form>
        <button
            class="text-sm underline"
            :disabled="busy"
            @click="
                registering = !registering;
                error = ''
            "
        >
            {{ registering ? 'Sign in to an existing account' : 'Create a new account' }}
        </button>
    </section>
</template>
