<script setup lang="ts">
import { Head } from '@inertiajs/vue3'
import { NotificationList } from '@inertiaui/notifications-vue'

import Layout from './Layout.vue'

defineOptions({ layout: Layout })
</script>

<template>
    <Head title="Inbox" />
    <h1 class="text-3xl font-semibold tracking-tight">Inbox</h1>
    <section class="overflow-hidden rounded-xl border border-slate-200 bg-white">
        <NotificationList data="notifications" />
    </section>
</template>
