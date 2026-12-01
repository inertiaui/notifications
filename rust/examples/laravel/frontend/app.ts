import './app.css'
import { createInertiaApp } from '@inertiajs/vue3'
import { initNotifications } from '@inertiaui/notifications-vue'
import { createApp, h, type DefineComponent } from 'vue'

const pages = import.meta.glob<DefineComponent>(['./Home.vue', './Notifications.vue'], { eager: true, import: 'default' })

initNotifications({ errorToasts: true, inbox: { poll: 30_000 } })

createInertiaApp({
    resolve: (name) => {
        const page = pages[`./${name}.vue`]
        if (page) return page
        throw new Error(`Unknown Inertia page: ${name}`)
    },
    title: (title) => `${title} · Inertia Notifications for Laravel Rust`,
    setup({ el, App, props, plugin }) {
        createApp({ render: () => h(App, props) })
            .use(plugin)
            .mount(el)
    },
})
