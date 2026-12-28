import { Fragment as e, Teleport as t, computed as n, createBlock as r, createCommentVNode as i, createElementBlock as a, createElementVNode as o, createSlots as s, createTextVNode as c, createVNode as l, defineComponent as u, guardReactiveProps as d, mergeModels as f, mergeProps as p, nextTick as m, normalizeClass as h, normalizeProps as g, normalizeStyle as _, onBeforeUnmount as v, onMounted as y, onUnmounted as b, onUpdated as x, openBlock as S, ref as C, renderList as w, renderSlot as T, resolveDynamicComponent as E, shallowRef as D, toDisplayString as O, toValue as k, unref as A, useId as j, useModel as M, watch as N, withCtx as P } from "vue";
import { InfiniteScroll as F, Link as I, http as L, router as R, socketId as z, usePage as B } from "@inertiajs/vue3";
import { extendTailwindMerge as ee } from "tailwind-merge";
import { animate as V, autoUpdateTopLayerPopover as H, cancelAnimations as te, createAnnouncer as ne, createPopoverController as re, createSwipeDismiss as ie, createTooltipController as U, isRightToLeft as ae, positionTopLayerPopover as oe, prefersReducedMotion as W, replacePlaceholders as se } from "@inertiaui/vanilla";
// ../js/types.ts
var ce = [
	"top-left",
	"top-center",
	"top-right",
	"bottom-left",
	"bottom-center",
	"bottom-right"
], le = [
	"get",
	"post",
	"put",
	"patch",
	"delete"
], ue = "inertiaui", de = "x-inertiaui-toasts", G = (e) => typeof e == "object" && !!e && !Array.isArray(e), K = (e) => typeof e == "string" ? e : null, fe = (e) => typeof e == "string" && /^[a-z][a-z\d-]*$/.test(e), q = (e) => G(e) && typeof e.uuid == "string" && typeof e.title == "string" && (e.type === void 0 || fe(e.type));
function pe(e) {
	if (typeof e != "string") return;
	let t = /^([a-z][a-z\d+.-]*):/i.exec(e.replace(/[\u0000-\u0020]/g, ""))?.[1]?.toLowerCase();
	return t === void 0 || t === "http" || t === "https" || t === "mailto" || t === "tel" ? e : void 0;
}
function me(e) {
	return Array.isArray(e) ? e.flatMap((e) => {
		if (!G(e) || typeof e.label != "string") return [];
		let t = pe(e.href);
		return t === void 0 && typeof e.event != "string" ? [] : [{
			label: e.label,
			href: t,
			method: le.includes(e.method) ? e.method : void 0,
			data: G(e.data) ? e.data : void 0,
			visit: G(e.visit) ? e.visit : void 0,
			external: e.external === !0 || void 0,
			newTab: e.newTab === !0 || void 0,
			event: typeof e.event == "string" ? e.event : void 0,
			payload: e.payload,
			keepOpen: e.keepOpen === !0 || void 0,
			altText: typeof e.altText == "string" ? e.altText : void 0,
			result: typeof e.result == "string" ? e.result : void 0
		}];
	}) : [];
}
var he = (e) => ({
	id: typeof e.id == "string" ? e.id : void 0,
	type: e.type,
	description: typeof e.description == "string" ? e.description : void 0,
	duration: typeof e.duration == "number" || e.duration === null ? e.duration : void 0,
	actions: me(e.actions),
	icon: typeof e.icon == "string" || e.icon === !1 ? e.icon : void 0,
	image: pe(e.image),
	dismissible: typeof e.dismissible == "boolean" ? e.dismissible : void 0,
	position: ce.includes(e.position) ? e.position : void 0,
	toaster: typeof e.toaster == "string" ? e.toaster : void 0,
	data: G(e.data) ? e.data : void 0,
	progress: typeof e.progress == "number" ? e.progress : void 0
});
function ge(e) {
	let t = /* @__PURE__ */ new Set();
	return (n) => {
		if (Array.isArray(n)) for (let r of n) q(r) && (t.has(r.uuid) || (t.add(r.uuid), e(r.title, he(r))));
	};
}
function _e(e, t) {
	let n = e?.[t];
	return G(n) ? n.toasts : void 0;
}
function ve(e) {
	let t = e[de];
	if (t) try {
		return JSON.parse(t);
	} catch {
		return;
	}
}
function ye(e) {
	if (e.headers["x-inertia"] === "true" && (typeof e.data != "string" || e.data.includes("\"flash\":"))) try {
		let t = (typeof e.data == "string" ? JSON.parse(e.data) : e.data)?.flash;
		return G(t) ? t : void 0;
	} catch {
		return;
	}
}
// ../js/actions.ts
function be(e) {
	let t = pe(e.href);
	return t !== void 0 && (e.method ?? "get") === "get" ? t : void 0;
}
function xe(e) {
	try {
		return new URL(e, window.location.href).origin === window.location.origin;
	} catch {
		return !1;
	}
}
function Se(e) {
	let t = new URL(window.location.href), n = new URL(e.url, t);
	for (let e of [t, n]) e.hash = "", e.searchParams.sort();
	return n.href === t.href;
}
function Ce(e) {
	return e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey;
}
function we(e) {
	let t = e.target;
	return typeof t?.closest == "function" && t.closest("a[href]") !== null;
}
function Te(e, t, n) {
	return !e.onClick && we(n) && (Ce(n) || e.external || e.newTab || !xe(t));
}
var Ee = 1500;
function De(e, t) {
	let n, r = () => {
		n !== void 0 && (clearTimeout(n), n = void 0, window.location.assign(t));
	};
	n = setTimeout(r, Ee), e.then(r, r);
}
function Oe(e, t, n, r, i) {
	r();
	let a = i?.();
	a && !Ce(n) && !t.newTab && (n.preventDefault(), De(a, e));
}
var ke = (e) => typeof e?.then == "function";
function Ae(e, t, n, r, i) {
	e.event && window.dispatchEvent(new CustomEvent(e.event, { detail: e.payload }));
	let a = e.onClick?.(t);
	if (ke(a)) return a.then(() => {
		i?.(), r(!0);
	}, () => r(!1)), "pending";
	let o = pe(e.href);
	if (o === void 0) return i?.(), "done";
	let s = e.method ?? "get";
	if (s === "get" && (e.external || e.newTab || !n || !xe(o))) {
		if (e.newTab) window.open(o, "_blank", "noopener"), i?.();
		else {
			let e = i?.();
			e ? De(e, o) : window.location.assign(o);
		}
		return "done";
	}
	if (!n) return "failed";
	let c = !1;
	return n.visit(o, {
		method: s,
		data: e.data,
		...s === "get" ? {} : {
			preserveState: Se,
			preserveScroll: Se
		},
		...e.visit,
		onSuccess: () => void (c = !0),
		onFinish: () => {
			c && i?.(), r(c);
		}
	}), "pending";
}
// ../js/cn.ts
var je = ee({ extend: { theme: { radius: ["iui-toast", "iui-inbox"] } } });
function J(...e) {
	return je(e.filter(Boolean).join(" "));
}
// ../js/icons.ts
var Me = (e, t) => Object.hasOwn(e, t) ? e[t] : void 0, Ne = {
	success: "M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16Zm3.857-9.809a.75.75 0 0 0-1.214-.882l-3.483 4.79-1.88-1.88a.75.75 0 1 0-1.06 1.061l2.5 2.5a.75.75 0 0 0 1.137-.089l4-5.5Z",
	info: "M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0Zm-7-4a1 1 0 1 1-2 0 1 1 0 0 1 2 0ZM9 9a.75.75 0 0 0 0 1.5h.253a.25.25 0 0 1 .244.304l-.459 2.066A1.75 1.75 0 0 0 10.747 15H11a.75.75 0 0 0 0-1.5h-.253a.25.25 0 0 1-.244-.304l.459-2.066A1.75 1.75 0 0 0 9.253 9H9Z",
	warning: "M8.485 2.495c.673-1.167 2.357-1.167 3.03 0l6.28 10.875c.673 1.167-.17 2.625-1.516 2.625H3.72c-1.347 0-2.189-1.458-1.515-2.625L8.485 2.495ZM10 5a.75.75 0 0 1 .75.75v3.5a.75.75 0 0 1-1.5 0v-3.5A.75.75 0 0 1 10 5Zm0 9a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z",
	error: "M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM8.28 7.22a.75.75 0 0 0-1.06 1.06L8.94 10l-1.72 1.72a.75.75 0 1 0 1.06 1.06L10 11.06l1.72 1.72a.75.75 0 1 0 1.06-1.06L11.06 10l1.72-1.72a.75.75 0 0 0-1.06-1.06L10 8.94 8.28 7.22Z"
}, Pe = "M6.28 5.22a.75.75 0 0 0-1.06 1.06L8.94 10l-3.72 3.72a.75.75 0 1 0 1.06 1.06L10 11.06l3.72 3.72a.75.75 0 1 0 1.06-1.06L11.06 10l3.72-3.72a.75.75 0 0 0-1.06-1.06L10 8.94 6.28 5.22Z", Fe = "M10 3a7 7 0 0 1 7 7", Ie = ["M10 2a6 6 0 0 0-6 6c0 1.887-.454 3.665-1.257 5.234a.75.75 0 0 0 .515 1.076 32.91 32.91 0 0 0 3.256.508 3.5 3.5 0 0 0 6.972 0 32.903 32.903 0 0 0 3.256-.508.75.75 0 0 0 .515-1.076A11.448 11.448 0 0 1 16 8a6 6 0 0 0-6-6ZM8.05 14.943a33.54 33.54 0 0 0 3.9 0 2 2 0 0 1-3.9 0Z"], Le = ["M4 8c0-.26.017-.517.049-.77l7.722 7.723a33.56 33.56 0 0 1-3.722-.01 2 2 0 0 0 3.862.15l1.134 1.134a3.5 3.5 0 0 1-6.53-1.409 32.91 32.91 0 0 1-3.257-.508.75.75 0 0 1-.515-1.076A11.448 11.448 0 0 0 4 8ZM17.266 13.9a.756.756 0 0 1-.068.116L6.389 3.207A6 6 0 0 1 16 8c.001 1.887.455 3.665 1.258 5.234a.75.75 0 0 1 .01.666ZM3.28 2.22a.75.75 0 0 0-1.06 1.06l14.5 14.5a.75.75 0 1 0 1.06-1.06L3.28 2.22Z"], Re = ["M1 11.27c0-.246.033-.492.099-.73l1.523-5.521A2.75 2.75 0 0 1 5.273 3h9.454a2.75 2.75 0 0 1 2.651 2.019l1.523 5.52c.066.239.099.485.099.732V15a2 2 0 0 1-2 2H3a2 2 0 0 1-2-2v-3.73Zm3.068-5.852A1.25 1.25 0 0 1 5.273 4.5h9.454a1.25 1.25 0 0 1 1.205.918l1.523 5.52c.006.02.01.041.015.062H14a1 1 0 0 0-.86.49l-.606 1.02a1 1 0 0 1-.86.49H8.236a1 1 0 0 1-.894-.553l-.448-.894A1 1 0 0 0 6 11H2.53l.015-.062 1.523-5.52Z"], ze = {
	dismiss: [Pe],
	bell: Ie,
	notification: Ie,
	read: ["M16.704 4.153a.75.75 0 0 1 .143 1.052l-8 10.5a.75.75 0 0 1-1.127.075l-4.5-4.5a.75.75 0 0 1 1.06-1.06l3.894 3.893 7.48-9.817a.75.75 0 0 1 1.05-.143Z"],
	unread: ["M3 4a2 2 0 0 0-2 2v1.161l8.441 4.221a1.25 1.25 0 0 0 1.118 0L19 7.162V6a2 2 0 0 0-2-2H3Z", "m19 8.839-7.77 3.885a2.75 2.75 0 0 1-2.46 0L1 8.839V14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V8.839Z"],
	archive: ["M2 3a1 1 0 0 0-1 1v1a1 1 0 0 0 1 1h16a1 1 0 0 0 1-1V4a1 1 0 0 0-1-1H2Z", "M2 7.5h16l-.811 7.71a2 2 0 0 1-1.99 1.79H4.802a2 2 0 0 1-1.99-1.79L2 7.5ZM7 11a1 1 0 0 1 1-1h4a1 1 0 1 1 0 2H8a1 1 0 0 1-1-1Z"],
	unarchive: Re,
	snooze: ["M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16Zm.75-13a.75.75 0 0 0-1.5 0v5c0 .414.336.75.75.75h4a.75.75 0 0 0 0-1.5h-3.25V5Z"],
	unsnooze: Re,
	mute: Le,
	unmute: Ie,
	pause: ["M2 10a8 8 0 1 1 16 0 8 8 0 0 1-16 0Zm5-2.25A.75.75 0 0 1 7.75 7h.5a.75.75 0 0 1 .75.75v4.5a.75.75 0 0 1-.75.75h-.5a.75.75 0 0 1-.75-.75v-4.5Zm4 0a.75.75 0 0 1 .75-.75h.5a.75.75 0 0 1 .75.75v4.5a.75.75 0 0 1-.75.75h-.5a.75.75 0 0 1-.75-.75v-4.5Z"],
	paused: Le,
	more: ["M3 10a1.5 1.5 0 1 1 3 0 1.5 1.5 0 0 1-3 0ZM8.5 10a1.5 1.5 0 1 1 3 0 1.5 1.5 0 0 1-3 0ZM15.5 8.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z"],
	delete: ["M8.75 1A2.75 2.75 0 0 0 6 3.75v.443c-.795.077-1.584.176-2.365.298a.75.75 0 1 0 .23 1.482l.149-.022.841 10.518A2.75 2.75 0 0 0 7.596 19h4.807a2.75 2.75 0 0 0 2.742-2.53l.841-10.52.149.023a.75.75 0 0 0 .23-1.482A41.03 41.03 0 0 0 14 4.193V3.75A2.75 2.75 0 0 0 11.25 1h-2.5ZM10 4c.84 0 1.673.025 2.5.075V3.75c0-.69-.56-1.25-1.25-1.25h-2.5c-.69 0-1.25.56-1.25 1.25v.325C8.327 4.025 9.16 4 10 4ZM8.58 7.72a.75.75 0 0 0-1.5.06l.3 7.5a.75.75 0 1 0 1.5-.06l-.3-7.5Zm4.34.06a.75.75 0 1 0-1.5-.06l-.3 7.5a.75.75 0 1 0 1.5.06l.3-7.5Z"],
	empty: Re,
	result: ["M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16Zm3.857-9.809a.75.75 0 0 0-1.214-.882l-3.483 4.79-1.88-1.88a.75.75 0 1 0-1.06 1.061l2.5 2.5a.75.75 0 0 0 1.137-.089l4-5.5Z"],
	announcement: ["M13.92 3.845a19.362 19.362 0 0 1-6.3 1.98C6.765 5.942 5.89 6 5 6a4 4 0 0 0-.504 7.969 15.97 15.97 0 0 0 1.271 3.34c.397.771 1.342 1 2.05.59l.867-.5c.726-.419.94-1.32.588-2.02-.166-.331-.315-.666-.448-1.004 1.8.357 3.511.963 5.096 1.78A17.964 17.964 0 0 0 15 10c0-2.162-.381-4.235-1.08-6.155ZM15.243 3.097A19.456 19.456 0 0 1 16.5 10c0 2.43-.445 4.758-1.257 6.904l-.03.077a.75.75 0 0 0 1.401.537 20.903 20.903 0 0 0 1.312-5.745 2 2 0 0 0 0-3.546 20.902 20.902 0 0 0-1.312-5.745.75.75 0 0 0-1.4.537l.029.078Z"]
}, Be = null;
function Ve(e) {
	Be = e;
}
function He(e, t = {}) {
	return Be?.(e, t) ?? null;
}
function Ue(e, t, n = {}, r) {
	let i = Me(n, e) ?? (r ? r(e, t) : He(e, t));
	return i == null || i === !1 ? void 0 : i;
}
// ../js/translations.ts
var We = {
	toaster_label: "Notifications",
	toaster_label_with_hotkey: ":label (:hotkey)",
	toaster_hotkey_alt: "Alt",
	toaster_hotkey_ctrl: "Ctrl",
	toaster_hotkey_meta: "Meta",
	toaster_hotkey_shift: "Shift",
	toaster_hotkey_separator: "+",
	toast_dismiss: "Dismiss: :title",
	toast_count: "×:count",
	toast_type_default: "",
	toast_type_success: "Success",
	toast_type_info: "Info",
	toast_type_warning: "Warning",
	toast_type_error: "Error",
	toast_type_loading: "",
	error_toast_403: "This action is unauthorized.",
	error_toast_419: "This page has expired.",
	error_toast_419_description: "Refresh the page and try again.",
	error_toast_429: "Too many requests.",
	error_toast_429_description: "Wait a moment and try again.",
	error_toast_5xx: "Something went wrong.",
	error_toast_5xx_description: "Try again later.",
	error_toast_network: "You appear to be offline.",
	error_toast_network_description: "Check your connection and try again.",
	inbox_title: "Notifications",
	inbox_bell: "Notifications",
	inbox_bell_new: "Notifications, :count new",
	inbox_bell_paused: ":label, paused",
	inbox_all: "All",
	inbox_unread: "Unread",
	inbox_archived: "Archived",
	inbox_snoozed: "Snoozed",
	inbox_mark_all_as_read: "Mark all as read",
	inbox_archive_all: "Archive all",
	inbox_more_actions: "More actions",
	inbox_item_control: ":action: :title",
	inbox_mark_as_read: "Mark as read",
	inbox_mark_as_unread: "Mark as unread",
	inbox_archive: "Archive",
	inbox_unarchive: "Move to inbox",
	inbox_snooze: "Snooze",
	inbox_unsnooze: "Unsnooze",
	inbox_mute: "Mute thread",
	inbox_unmute: "Unmute thread",
	inbox_muted: "Thread muted",
	inbox_delete: "Delete",
	inbox_select: "Select: :title",
	inbox_select_all: "Select all",
	inbox_selected: ":count selected",
	inbox_selection: "Selected notifications",
	inbox_read_selected: "Mark selected as read",
	inbox_unread_selected: "Mark selected as unread",
	inbox_snooze_selected: "Snooze selected",
	inbox_unsnooze_selected: "Unsnooze selected",
	inbox_archive_selected: "Archive selected",
	inbox_unarchive_selected: "Move selected to inbox",
	inbox_delete_selected: "Delete selected",
	inbox_clear_selection: "Clear selection",
	inbox_show_new: ":count new",
	inbox_snooze_until: "Snooze until",
	inbox_snoozed_until: "Snoozed until :time",
	inbox_snooze_later_today: "Later today",
	inbox_snooze_tomorrow: "Tomorrow",
	inbox_snooze_next_week: "Next week",
	inbox_pause: "Pause notifications",
	inbox_pause_for: "For :duration",
	inbox_pause_tomorrow: "Until tomorrow",
	inbox_paused_until: "Notifications paused until :time",
	inbox_resume: "Resume",
	inbox_show_more: "Show :count more",
	inbox_show_less: "Show less",
	inbox_unread_state: "Unread",
	inbox_actors_and_other: ":name and :other",
	inbox_actors_and_others: ":name and :count others",
	inbox_empty: "You have no notifications.",
	inbox_empty_unread: "You have no unread notifications.",
	inbox_empty_archived: "You have no archived notifications.",
	inbox_empty_snoozed: "You have no snoozed notifications.",
	inbox_error: "The notifications could not be loaded.",
	inbox_retry: "Try again",
	inbox_categories: "Categories",
	inbox_all_categories: "All categories",
	inbox_loading: "Loading notifications…",
	inbox_load_more: "Load more",
	inbox_view_all: "View all notifications",
	inbox_update_failed: "The notification could not be updated.",
	inbox_toast_view: "View",
	inbox_toast_view_alt: "Also in your notifications.",
	inbox_title_count: "(:count) :title",
	inbox_announcement: "Announcement",
	preferences_title: "Notification preferences",
	preferences_category: "Category",
	preferences_toggle: ":category: :channel",
	preferences_locked: "Always on",
	preferences_global: "All notifications",
	preferences_global_description: "Turn a channel off for every category, except those that are always on.",
	preferences_frequency: "Frequency",
	preferences_frequency_label: ":category: frequency",
	preferences_frequency_instant: "Instantly",
	preferences_frequency_hourly: "Hourly digest",
	preferences_frequency_daily: "Daily digest",
	preferences_frequency_weekly: "Weekly digest",
	preferences_push_device: "Push notifications on this device",
	preferences_push_off: "Off. Turn them on to get notifications on this device, even when the app is closed.",
	preferences_push_on: "On. This device gets the categories you chose for push notifications.",
	preferences_push_turn_on: "Turn on for this device",
	preferences_push_turn_off: "Turn off",
	preferences_push_turning_on: "Turning on…",
	preferences_push_turning_off: "Turning off…",
	preferences_push_blocked: "Notifications are blocked for this site. Allow them in your browser's site settings to turn on push notifications.",
	preferences_push_home_screen: "On iPhone and iPad, push notifications only work from the Home Screen. Tap Share, choose Add to Home Screen, and open the app from there.",
	preferences_push_insecure: "Push notifications need a secure connection. Open this site over HTTPS to turn them on.",
	preferences_push_brave: "Brave blocks push notifications until you turn on \"Use Google services for push messaging\" in its privacy settings. Turn it on, then try again.",
	preferences_push_failed: "Push notifications could not be turned on for this device.",
	preferences_push_failed_off: "Push notifications could not be turned off for this device.",
	preferences_push_retry: "Try again",
	preferences_push_devices: "Other devices with push notifications",
	preferences_push_device_name: ":browser on :platform",
	preferences_push_device_unknown: "Unknown browser",
	preferences_push_device_active: "Active :time",
	preferences_push_device_remove: "Remove",
	preferences_push_device_remove_label: "Remove :device",
	preferences_notification_hours: "Notification hours",
	preferences_notification_hours_description: "Outside these hours, emails wait and notifications arrive without a toast or a sound. Categories that are always on still send.",
	preferences_notification_hours_start: "From",
	preferences_notification_hours_end: "Until",
	preferences_notification_hours_day: "Notification hours on :day",
	preferences_notification_hours_off: "Notifications wait all day",
	preferences_notification_hours_add: "Add hours",
	preferences_notification_hours_add_label: "Add hours on :day",
	preferences_notification_hours_remove: "Remove",
	preferences_notification_hours_remove_label: "Remove :start to :end on :day",
	preferences_empty: "There are no notification preferences.",
	preferences_loading: "Loading preferences…",
	preferences_error: "The preferences could not be loaded.",
	preferences_retry: "Try again",
	preferences_save_failed: "Your preferences could not be saved.",
	preferences_push_device_remove_failed: "The device could not be removed."
}, Ge = Object.assign(Object.create(null), We);
function Ke(e) {
	for (let [t, n] of Object.entries(e)) n !== void 0 && (Ge[t] = n);
}
var qe = (e) => Object.hasOwn(Ge, e) ? Ge[e] : void 0;
function Je(e, t = {}) {
	return typeof e == "function" ? e(t) : se(e, t);
}
function Ye(e, t = {}) {
	let n = qe(e);
	return n === void 0 ? e : Je(n, t);
}
var Xe = (e, t) => e + t.replace(/[A-Z]/g, (e) => `_${e.toLowerCase()}`);
function Ze(e, t) {
	return Object.fromEntries(t.map((t) => [t, We[Xe(e, t)]]));
}
function Qe(e, t, n) {
	let r = (e) => n && Object.hasOwn(n, e) ? n[e] : void 0;
	return Object.fromEntries(t.map((t) => [t, r(t) ?? qe(Xe(e, t)) ?? Xe(e, t)]));
}
// ../js/inbox.ts
var $e = [
	"read",
	"unread",
	"seen",
	"archive",
	"unarchive",
	"snooze",
	"unsnooze",
	"delete"
], et = [
	"snooze",
	"archive",
	"mute",
	"delete"
], tt = [
	"snooze",
	"archive",
	"mute"
], nt = {
	archive: "archive",
	unarchive: "archive",
	snooze: "snooze",
	unsnooze: "snooze",
	delete: "delete"
}, rt = (e, t) => (e !== "snoozed" || t.includes("snooze")) && (e !== "archived" || t.includes("archive")), it = 100, at = "inertiauiInbox", Y = (e) => e ? Date.parse(e) : NaN, ot = ({ counts: e, category: t, categoryCounts: n }) => t === null ? e.unread : n[t] ?? 0, st = (e) => e.expiresAt !== null && Y(e.expiresAt) <= Date.now(), ct = (e, t = Date.now()) => e.snoozedUntil !== null && Y(e.snoozedUntil) > t, lt = (e, t, n) => {
	if (t === null || n === 0) return e;
	let { [t]: r = 0, ...i } = e, a = Math.max(0, r + n);
	return a === 0 ? i : {
		...i,
		[t]: a
	};
}, ut = (e, t) => Y(e.createdAt) === Y(t.createdAt) ? e.total === t.total ? (e.revision ?? 0) > (t.revision ?? 0) : e.total > t.total : Y(e.createdAt) > Y(t.createdAt), dt = (e, t) => e.type === t.type && e.title === t.title && e.body === t.body && e.url === t.url && e.toast === t.toast, ft = (e, t) => {
	let n = new Map(t.map((e) => [e.id, e])), r = e.filter((e) => {
		let t = n.get(e.id);
		return t === void 0 || ut(e, t);
	}), i = new Set(r.map((e) => e.id));
	return [...r, ...t.filter((e) => !i.has(e.id))];
}, pt = (e, { latest: t, latestIds: n }) => t !== null && (Y(e.createdAt) < Y(t) || Y(e.createdAt) === Y(t) && n.includes(e.id)), mt = (e) => G(e) ? {
	name: K(e.name) ?? void 0,
	avatar: pe(e.avatar)
} : null;
function ht(e) {
	if (!G(e) || typeof e.id != "string" || typeof e.title != "string" || typeof e.createdAt != "string") return;
	let t = mt(e.actor), n = (Array.isArray(e.actors) ? e.actors.map(mt) : [t]).filter((e) => e !== null);
	return {
		id: e.id,
		type: K(e.type) ?? "",
		title: e.title,
		body: K(e.body),
		icon: K(e.icon),
		image: pe(e.image) ?? null,
		url: pe(e.url) ?? null,
		actions: me(e.actions),
		actor: t,
		actors: n,
		actorCount: typeof e.actorCount == "number" ? e.actorCount : n.length,
		total: typeof e.total == "number" ? e.total : 1,
		category: K(e.category),
		group: K(e.group),
		toast: fe(e.toast) ? e.toast : null,
		data: G(e.data) ? e.data : {},
		readAt: K(e.readAt),
		seenAt: K(e.seenAt),
		archivedAt: K(e.archivedAt),
		snoozedUntil: K(e.snoozedUntil),
		result: K(e.result),
		muted: e.muted === !0,
		...e.quiet === !0 ? { quiet: !0 } : {},
		createdAt: e.createdAt,
		revision: typeof e.revision == "number" ? e.revision : null,
		announcement: e.announcement === !0,
		expiresAt: K(e.expiresAt)
	};
}
var gt = (e) => Array.isArray(e) ? {} : G(e) ? Object.fromEntries(Object.entries(e).filter((e) => typeof e[1] == "number")) : void 0, _t = (e) => {
	let t = G(e) ? gt(e.categories) : void 0;
	return G(e) && typeof e.unread == "number" && typeof e.unseen == "number" && typeof e.revision == "number" && (e.latest === null || typeof e.latest == "string") && Array.isArray(e.latestIds) && t !== void 0 ? {
		unread: e.unread,
		unseen: e.unseen,
		categories: t,
		revision: e.revision,
		counted: {
			latest: e.latest,
			latestIds: e.latestIds.filter((e) => typeof e == "string")
		},
		context: K(e.context)
	} : void 0;
}, vt = (e) => G(e) ? Object.fromEntries(Object.entries(e).filter((e) => typeof e[1] == "string")) : {}, yt = (e) => Array.isArray(e) ? e.filter((e) => e === "tomorrow" || typeof e == "number" && Number.isInteger(e) && e > 0) : It, bt = (e) => G(e) ? Object.fromEntries(Object.entries(e).filter((e) => G(e[1])).map(([e, t]) => [e, {
	label: K(t.label) ?? e,
	category: K(t.category),
	data: G(t.data) ? Object.fromEntries(Object.entries(t.data).filter((e) => [
		"string",
		"number",
		"boolean"
	].includes(typeof e[1]))) : {}
}])) : {}, xt = (e, t) => t !== void 0 && (t.category === null || e.category === t.category) && Object.entries(t.data).every(([t, n]) => e.data[t] === n);
function St(e) {
	if (!G(e)) return;
	if (e.kind === "item") return typeof e.id == "string" ? {
		kind: "item",
		id: e.id,
		readAt: K(e.readAt),
		seenAt: K(e.seenAt),
		archivedAt: K(e.archivedAt),
		snoozedUntil: K(e.snoozedUntil),
		result: K(e.result)
	} : void 0;
	if (e.kind === "delete") return Array.isArray(e.ids) ? {
		kind: "delete",
		ids: e.ids.filter((e) => typeof e == "string")
	} : void 0;
	if (e.kind === "update") {
		let t = ht(e.item);
		return t === void 0 ? void 0 : {
			kind: "update",
			item: t
		};
	}
	if (e.kind === "mute") return typeof e.group == "string" ? {
		kind: "mute",
		group: e.group,
		muted: e.muted === !0
	} : void 0;
	if (e.kind === "pause") return e.until === null || typeof e.until == "string" ? {
		kind: "pause",
		until: e.until
	} : void 0;
	if (e.kind === "items") {
		let t = $e.find((t) => t === e.action);
		if (t === void 0 || t === "delete" || !Array.isArray(e.ids) || typeof e.at != "string" || t === "snooze" && typeof e.until != "string") return;
		let n = e.ids.filter((e) => typeof e == "string");
		return t === "snooze" ? {
			kind: "items",
			action: t,
			ids: n,
			at: e.at,
			until: e.until
		} : {
			kind: "items",
			action: t,
			ids: n,
			at: e.at
		};
	}
	if (typeof e.before != "string" || Number.isNaN(Y(e.before))) return;
	let t = Array.isArray(e.ids) ? e.ids.filter((e) => typeof e == "string") : null, n = K(e.category);
	return e.kind === "archive" ? {
		kind: "archive",
		before: e.before,
		ids: t,
		category: n,
		onlyRead: e.onlyRead === !0
	} : e.kind === "read" || e.kind === "seen" ? {
		kind: e.kind,
		before: e.before,
		ids: t,
		category: n
	} : void 0;
}
var Ct = (e, t) => t.split(".").reduce((e, t) => G(e) ? e[t] : void 0, e), wt = () => ({
	unread: 0,
	unseen: 0,
	categories: {}
}), Tt = 2147483647, Et = (e, { before: t, ids: n, category: r }) => {
	if (r !== null && e.category !== r) return !1;
	let i = Y(e.createdAt);
	return i < Y(t) || i === Y(t) && (n === null || n.includes(e.id));
}, Dt = (e, t, n) => Et(e, t) ? t.kind === "archive" ? e.archivedAt === null && (!t.onlyRead || e.readAt !== null) ? {
	...e,
	archivedAt: n
} : e : t.kind === "seen" ? e.seenAt === null ? {
	...e,
	seenAt: n
} : e : e.readAt === null && e.archivedAt === null && !ct(e) ? {
	...e,
	readAt: n,
	seenAt: e.seenAt ?? n
} : e : e, Ot = (e, { action: t, ids: n, at: r, until: i }) => n.includes(e.id) ? t === "read" ? e.readAt === null ? {
	...e,
	readAt: r,
	seenAt: e.seenAt ?? r
} : e : t === "unread" ? e.readAt === null ? e : {
	...e,
	readAt: null
} : t === "seen" ? e.seenAt === null ? {
	...e,
	seenAt: r
} : e : t === "archive" ? e.archivedAt === null ? {
	...e,
	archivedAt: r
} : e : t === "unarchive" ? e.archivedAt === null ? e : {
	...e,
	archivedAt: null
} : t === "snooze" ? i === void 0 ? e : {
	...e,
	snoozedUntil: i
} : t === "unsnooze" ? e.snoozedUntil === null ? e : {
	...e,
	snoozedUntil: null
} : e : e, kt = (e, t, n) => t.kind === "items" ? Ot(e, t) : Dt(e, t, n), At = ({ readAt: e, seenAt: t, archivedAt: n, snoozedUntil: r, result: i }) => ({
	readAt: e,
	seenAt: t,
	archivedAt: n,
	snoozedUntil: r,
	result: i
});
function jt() {
	let e, t = at, n, r = 0, i, a, o = null, s = null, c = tt, l = !0, u = {}, d = It, f = {}, p = null, m, h, g = {
		unread: 0,
		unseen: 0
	}, _ = {}, v = [], y = [], b = "all", x = null, S = "idle", C = !1, w = !1, T = null, E = 0, D, O = {}, k = 0, A = 0, j = /* @__PURE__ */ new Set(), M = /* @__PURE__ */ new Map(), N = [], P = [], F = /* @__PURE__ */ new Set(), I = /* @__PURE__ */ new Set(), L = /* @__PURE__ */ new Map(), R = /* @__PURE__ */ new Map(), z = /* @__PURE__ */ new Map(), B = !1, ee = {
		until: null,
		revision: -Infinity
	}, V = null, H, te = null, ne = /* @__PURE__ */ new Set(), re = /* @__PURE__ */ new Set(), ie = /* @__PURE__ */ new Set(), U = /* @__PURE__ */ new Set(), ae, oe = (e, t, n) => {
		let r = M.get(e);
		(!r || n > r.revision) && M.set(e, {
			state: t,
			revision: n
		});
	}, W = (e) => {
		let t = L.get(e.id), n = e.revision ?? -Infinity, r = e;
		t !== void 0 && (t.revision ?? -Infinity) > n && (r = t, n = t.revision ?? n);
		let i = r.group === null ? void 0 : z.get(r.group);
		i !== void 0 && i.revision > n && (r = {
			...r,
			muted: i.muted
		});
		let a = M.get(e.id);
		a && a.revision > n && (r = {
			...r,
			...a.state
		}, n = a.revision);
		for (let e of N) e.revision > n && (r = kt(r, e.change, e.at));
		for (let t of P) t.kind === "bulk" ? r = kt(r, t.change, t.at) : t.kind === "mute" && t.group === r.group ? r = {
			...r,
			muted: t.muted
		} : t.kind === "item" && t.id === e.id && (t.createdAt === null || Y(e.createdAt) <= Y(t.createdAt)) && (r = {
			...r,
			...t.state
		});
		return r;
	}, se = (e) => I.has(e) || P.some((t) => t.kind === "delete" && t.ids.includes(e)), ce = (e) => {
		let t = R.get(e.id);
		return t !== void 0 && (e.revision ?? -Infinity) <= t;
	}, le = (e, t, n = null) => se(e.id) || ce(e) || st(e) || n !== null && e.category !== n ? !1 : t === "archived" || e.archivedAt !== null ? t === "archived" && e.archivedAt !== null : ct(e) === (t === "snoozed") ? t === "unread" ? e.readAt === null || F.has(e.id) : t === "all" || t === "snoozed" || xt(e, Object.hasOwn(f, t) ? f[t] : void 0) : !1, ue = () => {
		let e = P.reduce((e, t) => t.kind === "pause" ? t.until : e, void 0), t = e === void 0 ? ee.until : e;
		return B && t !== null && Y(t) > Date.now() ? t : null;
	}, de = (e) => {
		e !== te && (clearTimeout(H), H = void 0, te = e, e !== null && (H = setTimeout(() => {
			te = null, ue() === null ? q() : de(e);
		}, Math.min(Y(e) - Date.now(), Tt))));
	}, fe = (e, t) => {
		t > ee.revision && (ee = {
			until: e,
			revision: t
		});
	}, q = () => {
		let e = ue();
		de(e), ae = {
			url: a,
			user: i,
			channel: o,
			announcementsChannel: s,
			allowedActions: c,
			selectable: l,
			categoryFilter: u,
			tabs: f,
			counts: g,
			items: ft(y, v).map(W).filter((e) => le(e, b, x)),
			arrived: y,
			filter: b,
			category: x,
			categoryCounts: _,
			status: S,
			loadingMore: C,
			moreFailed: w,
			hasMore: T !== null,
			pendingActions: O,
			pausedUntil: e,
			canPause: B,
			pausePresets: d
		}, ne.forEach((e) => e());
	};
	q();
	let me = ae, he = (e) => {
		for (let t of e) {
			let e = Y(t.createdAt);
			D === void 0 || e > Y(D.at) ? D = {
				at: t.createdAt,
				ids: /* @__PURE__ */ new Set([t.id])
			} : e === Y(D.at) && D.ids.add(t.id), t.revision !== null && oe(t.id, At(t), t.revision);
		}
	}, ge = () => (/* @__PURE__ */ new Date()).toISOString(), _e = () => h !== void 0 && h.counted.latest !== null && (D === void 0 || Y(h.counted.latest) > Y(D.at)), ve = (e) => e.archivedAt === null && !ct(e), ye = (e) => ve(e) ? {
		unread: +(e.readAt === null),
		unseen: +(e.seenAt === null)
	} : {
		unread: 0,
		unseen: 0
	}, Se = (e) => {
		let { unread: t, unseen: n } = ye(e);
		g = {
			unread: g.unread + t,
			unseen: g.unseen + n
		}, _ = lt(_, e.category, t);
	}, we = (e) => h === void 0 || !pt(e, h.counted), Ee = () => {
		if (!(h === void 0 || P.length > 0)) {
			g = {
				unread: h.unread,
				unseen: h.unseen
			}, _ = h.categories;
			for (let e of y) we(e) && Se(W(e));
		}
	}, De = (e) => {
		let t = _t(G(e) ? e.counts : void 0);
		!t || t.context !== p || h !== void 0 && t.revision < h.revision || (h = t, Ee());
	}, ke = ({ unread: e, unseen: t, categories: n }, r) => {
		g = {
			unread: Math.max(0, g.unread + r * e),
			unseen: Math.max(0, g.unseen + r * t)
		}, _ = Object.entries(n).reduce((e, [t, n]) => lt(e, t, r * n), _);
	}, je = (e, t) => {
		if (e.kind === "item") {
			let { kind: n, id: r, ...i } = e;
			oe(r, i, t);
		} else if (e.kind === "delete") J(e.ids);
		else if (e.kind === "update") {
			let n = {
				...e.item,
				revision: e.item.revision ?? t
			}, r = L.get(n.id);
			(r === void 0 || (r.revision ?? 0) < n.revision) && L.set(n.id, n), oe(n.id, At(n), n.revision);
		} else if (e.kind === "mute") {
			let n = z.get(e.group);
			(n === void 0 || n.revision < t) && z.set(e.group, {
				muted: e.muted,
				revision: t
			});
		} else e.kind === "pause" ? fe(e.until, t) : N = [...N, {
			change: e,
			at: ge(),
			revision: t
		}];
	}, J = (e) => {
		e.forEach((e) => I.add(e)), y = y.filter((e) => !I.has(e.id)), v = v.filter((e) => !I.has(e.id));
	}, Me = (e) => y.some((t) => t.id === e.id && !ut(e, t)) || [...v, ...L.values()].some((t) => t.id === e.id && ut(t, e) && !dt(t, e)), Ne = (e) => {
		(M.has(e.id) || y.some((t) => t.id === e.id) || v.some((t) => t.id === e.id)) && (R.set(e.id, e.revision ?? Infinity), y = y.filter((t) => t.id !== e.id), v = v.filter((t) => t.id !== e.id), Ee(), q(), Je.refresh());
	}, Pe = () => {
		r++, E++, i = void 0, a = void 0, o = null, s = null, c = tt, l = !0, u = {}, d = It, f = {}, p = null, m = void 0, h = void 0, g = {
			unread: 0,
			unseen: 0
		}, _ = {}, v = [], y = [], b = "all", x = null, S = "idle", C = !1, w = !1, T = null, D = void 0, O = {}, M.clear(), N = [], P = [], F.clear(), I.clear(), L.clear(), R.clear(), z.clear(), B = !1, ee = {
			until: null,
			revision: -Infinity
		}, V = null;
	}, Fe = async (t) => {
		let n = new URLSearchParams({ filter: b });
		x !== null && n.set("category", x), t && n.set("cursor", t);
		let r = await e.request("get", `${a}?${n.toString()}`);
		return {
			items: G(r) && Array.isArray(r.items) ? r.items.map(ht).filter((e) => e !== void 0) : [],
			cursor: G(r) && typeof r.nextCursor == "string" ? r.nextCursor : null,
			body: r
		};
	}, Ie = async (t, i, o) => {
		if (!e || a === void 0) return;
		let s = r;
		P = [...P, t], ke(t.delta, 1), q();
		try {
			let n = await e.request("post", `${a}/${i}`, o);
			if (s !== r) return;
			let c = G(n) ? n : {}, l = St(c.change), u = _t(c.counts)?.revision;
			if (!l || u === void 0) throw Error("The inbox endpoint answered without the change and the counts.");
			P = P.filter((e) => e !== t), je(l, u), De(c), U.forEach((e) => e({
				change: l,
				counts: c.counts
			}));
		} catch (e) {
			if (s !== r) return;
			P = P.filter((e) => e !== t), ke(t.delta, -1), n?.(e);
		}
		Ee(), q();
	}, Le = (e) => e.reduce((e, { before: t, after: n }) => {
		let r = ye(t), i = n === void 0 ? {
			unread: 0,
			unseen: 0
		} : ye(n), a = i.unread - r.unread;
		return {
			unread: e.unread + a,
			unseen: e.unseen + i.unseen - r.unseen,
			categories: t.category === null || a === 0 ? e.categories : lt(e.categories, t.category, a)
		};
	}, wt()), Re = (e, t, n) => {
		let r = t.map((e) => e.id);
		if (e === "delete") return Ie({
			kind: "delete",
			ids: r,
			delta: Le(t.map((e) => ({
				before: e,
				after: void 0
			})))
		}, "batch", {
			action: e,
			ids: r
		});
		let i = {
			kind: "items",
			action: e,
			ids: r,
			at: ge(),
			...n === void 0 ? {} : { until: n }
		}, a = Le(t.map((e) => ({
			before: e,
			after: Ot(e, i)
		})));
		return e === "seen" ? Ie({
			kind: "bulk",
			change: i,
			at: i.at,
			delta: a
		}, "seen/items", { ids: r }) : Ie({
			kind: "bulk",
			change: i,
			at: i.at,
			delta: a
		}, "batch", {
			action: e,
			ids: r,
			...n === void 0 ? {} : { until: n }
		});
	}, ze = (e, t, n, r) => {
		let i = ye(e), a = ye({
			...e,
			...t
		}), o = a.unread - i.unread;
		return Ie({
			kind: "item",
			id: e.id,
			state: t,
			createdAt: e.createdAt,
			delta: {
				unread: o,
				unseen: a.unseen - i.unseen,
				categories: e.category === null ? {} : { [e.category]: o }
			}
		}, `${encodeURIComponent(e.id)}/${n}`, r);
	}, Be = (e, t, n) => Ie({
		kind: "mute",
		group: t,
		muted: n,
		delta: wt()
	}, `${encodeURIComponent(e.id)}/${n ? "mute" : "unmute"}`), Ve = (e, t, n, r, i) => {
		let a = D ? {
			before: D.at,
			ids: [...D.ids]
		} : {
			before: ge(),
			ids: null
		}, o = {
			...D ? a : {},
			...t === null ? {} : { category: t },
			...i
		};
		return Ie({
			kind: "bulk",
			change: {
				...e,
				...a,
				category: t
			},
			at: ge(),
			delta: n
		}, r, Object.keys(o).length > 0 ? o : void 0);
	}, He = (e, t = null) => {
		if (t !== null) {
			let n = e ? _[t] ?? 0 : 0;
			return {
				unread: -n,
				unseen: 0,
				categories: n === 0 ? {} : { [t]: -n }
			};
		}
		return {
			unread: e ? -g.unread : 0,
			unseen: -g.unseen,
			categories: e ? Object.fromEntries(Object.entries(_).map(([e, t]) => [e, -t])) : {}
		};
	}, Ue = (e) => {
		let t = y.find((t) => t.id === e) ?? v.find((t) => t.id === e);
		return t && W(t);
	}, We = (e) => {
		let t = typeof e == "string" ? e : e.id, n = typeof e == "string" ? Ue(e) : W(e), r = ge();
		return n === void 0 ? Ie({
			kind: "item",
			id: t,
			state: { readAt: r },
			delta: wt(),
			createdAt: null
		}, `${encodeURIComponent(t)}/read`) : n.readAt === null ? (F.add(t), ze(n, {
			readAt: r,
			seenAt: n.seenAt ?? r
		}, "read")) : Promise.resolve();
	}, Ge = (e, t) => {
		let n = typeof e == "string" ? e : e.id, r = typeof e == "string" ? Ue(e) : W(e), i = `${encodeURIComponent(n)}/complete`;
		if (r === void 0) return Ie({
			kind: "item",
			id: n,
			state: {},
			delta: wt(),
			createdAt: null
		}, i, { action: t });
		let a = r.actions[t]?.result;
		return a === void 0 ? Promise.resolve() : ze(r, { result: a }, "complete", { action: t });
	}, Ke = (e, t) => {
		let n = r;
		return () => n === r ? Ge(e, t) : Promise.resolve();
	}, qe = (e) => c.includes(e), Je = {
		subscribe(e) {
			return ne.add(e), () => ne.delete(e);
		},
		getSnapshot: () => ae,
		getServerSnapshot: () => me,
		connect(r, i = {}) {
			e = r, t = i.prop ?? t, n = i.onFailure ?? n;
		},
		sync(e, n) {
			let r = Ct(e, t), h = n === "history" || n === "cached";
			if (!G(r)) {
				r === null && !h && a !== void 0 && (Pe(), q());
				return;
			}
			let g = K(r.user) ?? void 0;
			if (g !== i) {
				if (h) return;
				Pe(), i = g;
			}
			if (a = K(r.url) ?? a, o = K(r.channel), s = K(r.announcementsChannel), f = bt(r.tabs), p = K(r.context), B = G(r.pause), !h) {
				let e = r.allowedActions;
				c = Array.isArray(e) ? et.filter((t) => e.includes(t)) : tt, l = r.selectable !== !1, u = vt(r.categoryFilter), d = yt(G(r.pause) ? r.pause.presets : void 0);
			}
			rt(b, c) || (b = "all", S !== "idle" && Je.load()), !h && r !== m && (F.clear(), De({ counts: r }), V = r.push ?? null, G(r.pause) && fe(K(r.pause.until), typeof r.revision == "number" ? r.revision : 0)), m = r, q();
		},
		async load(t, n) {
			if (!e || a === void 0) return;
			let i = r, o = ++E;
			x = n === void 0 ? t === void 0 ? x : null : n, b = t ?? b, b = rt(b, c) ? b : "all", S = "loading", C = !1, w = !1, F.clear(), q();
			try {
				let e = await Fe(null);
				i === r && o === E && (v = e.items, T = e.cursor, S = "ready", he(e.items), De(e.body));
			} catch {
				i === r && o === E && (S = "error");
			}
			q();
		},
		async loadMore({ retry: t = !1 } = {}) {
			if (!e || a === void 0 || T === null || C || S !== "ready" || w && !t) return;
			let n = r, i = E;
			C = !0, w = !1, q();
			let o = await Fe(T).catch(() => void 0);
			if (n === r && i === E) {
				if (o === void 0) w = !0;
				else {
					let e = new Set(v.map((e) => e.id));
					v = [...v, ...o.items.filter((t) => !e.has(t.id))], T = o.cursor, he(o.items);
				}
				C = !1, q();
			}
		},
		async refresh() {
			if (!e || a === void 0) return;
			let t = r;
			try {
				let n = await e.request("get", `${a}/counts`);
				t === r && (De(n), q());
			} catch {}
		},
		async loadArrival(t, n = null) {
			if (!e || a === void 0 || n !== null && n !== p) return;
			let i = r;
			try {
				let n = await e.request("get", `${a}/${encodeURIComponent(t)}`);
				return i === r && G(n) ? Je.receive(n.item, n.counts) : void 0;
			} catch {
				return;
			}
		},
		receive(e, t) {
			let n = ht(e);
			if (!n || a === void 0 || I.has(n.id) || Me(n)) return;
			let r = G(e) ? K(e.context) : null;
			if (p !== null && r !== null && r !== p) {
				Ne(n);
				return;
			}
			R.delete(n.id), y = [n, ...y.filter((e) => e.id !== n.id)].sort((e, t) => Y(t.createdAt) - Y(e.createdAt)), he([n]);
			let i = W(n);
			return De({ counts: t }), P.length > 0 || h === void 0 ? we(n) && Se(i) : Ee(), q(), k > 0 && S === "ready" && le(i, b, x) && i.seenAt === null && Je.markAllAsSeen(), re.forEach((e) => e(n)), n;
		},
		onArrival(e) {
			return re.add(e), () => re.delete(e);
		},
		receiveChange(e) {
			let t = G(e) ? e.change : void 0, n = St(t), r = _t(G(e) ? e.counts : void 0);
			if (!n || r === void 0 || a === void 0) return;
			let { revision: i } = r;
			(r.context === p || n.kind !== "read" && n.kind !== "seen" && n.kind !== "archive") && (n.kind === "item" && G(t) && G(t.item) && Je.receive({
				...t.item,
				revision: t.item.revision ?? i
			}), je(n, i), De(e), q(), ie.forEach((e) => e(n)));
		},
		onChange(e) {
			return ie.add(e), () => ie.delete(e);
		},
		apply: W,
		belongs: le,
		remember: he,
		markAsRead: We,
		complete: Ge,
		completer: Ke,
		pushSettings: () => V,
		context: () => p,
		onSaved(e) {
			return U.add(e), () => U.delete(e);
		},
		markAsUnread(e) {
			let t = W(e);
			return t.readAt === null ? Promise.resolve() : ze(t, { readAt: null }, "unread");
		},
		archive(e) {
			let t = W(e);
			return !qe("archive") || t.archivedAt !== null ? Promise.resolve() : ze(t, { archivedAt: ge() }, "archive");
		},
		unarchive(e) {
			let t = W(e);
			return !qe("archive") || t.archivedAt === null ? Promise.resolve() : ze(t, { archivedAt: null }, "unarchive");
		},
		snooze(e, t) {
			if (!qe("snooze")) return Promise.resolve();
			let n = W(e), r = new Date(t).toISOString();
			return ze(n, { snoozedUntil: r }, "snooze", { until: r });
		},
		unsnooze(e) {
			let t = W(e);
			return !qe("snooze") || t.snoozedUntil === null ? Promise.resolve() : ze(t, { snoozedUntil: null }, "unsnooze");
		},
		mute(e) {
			let t = W(e);
			return !qe("mute") || t.group === null || t.muted ? Promise.resolve() : Be(t, t.group, !0);
		},
		unmute(e) {
			let t = W(e);
			return !qe("mute") || t.group === null || !t.muted ? Promise.resolve() : Be(t, t.group, !1);
		},
		pause(e) {
			let t = new Date(e).toISOString();
			return B ? Ie({
				kind: "pause",
				until: t,
				delta: wt()
			}, "pause", { until: t }) : Promise.resolve();
		},
		resume() {
			return ue() === null ? Promise.resolve() : Ie({
				kind: "pause",
				until: null,
				delta: wt()
			}, "resume");
		},
		batch(e, t, n) {
			let r = nt[e];
			if (e !== "seen" && !l || r !== void 0 && !qe(r)) return Promise.resolve();
			if (e === "snooze" && n === void 0) return Promise.reject(/* @__PURE__ */ TypeError("Snoozing notifications needs the time to snooze them until."));
			let i = t.map(W), a = e === "snooze" && n !== void 0 ? new Date(n).toISOString() : void 0, o = [];
			for (let t = 0; t < i.length; t += it) o.push(Re(e, i.slice(t, t + it), a));
			return Promise.all(o).then(() => void 0);
		},
		delete(e) {
			if (!qe("delete")) return Promise.resolve();
			let t = W(e), { unread: n, unseen: r } = ye(t);
			return Ie({
				kind: "delete",
				ids: [t.id],
				delta: {
					unread: -n,
					unseen: -r,
					categories: t.category === null ? {} : { [t.category]: -n }
				}
			}, `${encodeURIComponent(t.id)}/delete`);
		},
		markAllAsRead({ category: e = x } = {}) {
			return Ve({ kind: "read" }, e, He(!0, e), "read");
		},
		markAllAsSeen() {
			return g.unseen === 0 ? Promise.resolve() : Ve({ kind: "seen" }, null, He(!1), "seen");
		},
		archiveAll({ onlyRead: e = !1, category: t = x } = {}) {
			if (!qe("archive")) return Promise.resolve();
			let n = e ? wt() : He(!0, t);
			return Ve({
				kind: "archive",
				onlyRead: e
			}, t, n, "archive", { read: e });
		},
		async opened(e, { markAllAsSeen: t = !0, categories: n } = {}) {
			t && k++, A++, j.forEach((e) => e());
			let r = t ? g.unseen > 0 : _e(), i = e !== void 0 && !e.includes(b) ? e[0] ?? b : b, a = n !== void 0 && x !== null && !n.includes(x) ? null : x;
			i !== b || a !== x ? await Je.load(i, a) : (S !== "ready" || r) && await Je.load(), t && S === "ready" && await Je.markAllAsSeen();
		},
		closed({ markAllAsSeen: e = !0 } = {}) {
			e && (k = Math.max(0, k - 1)), A = Math.max(0, A - 1);
		},
		panelOpen: () => A > 0,
		onPanelOpened(e) {
			return j.add(e), () => j.delete(e);
		},
		open(t, n) {
			if (n?.defaultPrevented) return;
			We(t);
			let r = pe(t.url);
			r === void 0 || n && Ce(n) || (n?.preventDefault(), !xe(r) || !e ? window.location.assign(r) : e.visit(r, {}));
		},
		runAction(t, n, i) {
			let a = t.actions[n];
			if (!a || i?.defaultPrevented) return;
			let o = be(a);
			if (i && o !== void 0 && Te(a, o, i)) {
				a.event && !Ce(i) && window.dispatchEvent(new CustomEvent(a.event, { detail: a.payload })), Oe(o, a, i, () => void We(t), a.result === void 0 ? void 0 : () => Ge(t, n));
				return;
			}
			if (i?.preventDefault(), O[t.id] !== void 0) return;
			We(t);
			let s = r, c = a.result === void 0 ? void 0 : Ke(t, n);
			Ae(a, t, e, () => {
				if (s !== r) return;
				let { [t.id]: e, ...n } = O;
				O = n, q();
			}, c) === "pending" && (O = {
				...O,
				[t.id]: n
			}, q());
		}
	};
	return Je;
}
function Mt(e, t, n, r = null) {
	return ft(e.getSnapshot().arrived, t).map((t) => e.apply(t)).filter((t) => e.belongs(t, n, r));
}
function Nt(e, t = !0) {
	let n = [], r = /* @__PURE__ */ new Map();
	for (let i of e) {
		let e = t ? i.group : null, a = e === null ? void 0 : r.get(e);
		if (a) a.others.push(i);
		else {
			let t = {
				key: e === null ? i.id : `group:${e}`,
				item: i,
				others: []
			};
			n.push(t), e !== null && r.set(e, t);
		}
	}
	return n;
}
function Pt(e = {}, t = /* @__PURE__ */ new Date()) {
	let n = Xt(e), r = (e) => {
		let n = new Date(t);
		return n.setDate(t.getDate() + e), n.setHours(9, 0, 0, 0), n;
	}, i = new Date(t.getTime() + 108e5), a = i.getDate() === t.getDate() ? [{
		label: Z(n.snoozeLaterToday),
		until: i
	}] : [], o = (8 - t.getDay()) % 7 || 7;
	return [
		...a,
		{
			label: Z(n.snoozeTomorrow),
			until: r(1)
		},
		...o > 1 ? [{
			label: Z(n.snoozeNextWeek),
			until: r(o)
		}] : []
	];
}
function Ft(e, t, n) {
	let r = new Date(e), i = new Date(t).toDateString() === r.toDateString();
	return r.toLocaleString(n, i ? {
		hour: "numeric",
		minute: "2-digit"
	} : {
		weekday: "short",
		hour: "numeric",
		minute: "2-digit"
	});
}
var It = [
	30,
	60,
	120,
	"tomorrow"
];
function Lt(e, t = /* @__PURE__ */ new Date()) {
	if (e !== "tomorrow") return new Date(t.getTime() + e * 6e4);
	let n = new Date(t);
	return n.setDate(t.getDate() + 1), n.setHours(8, 0, 0, 0), n;
}
function Rt(e, t, n) {
	return e.filter((e) => e === "tomorrow" || Number.isFinite(e) && e > 0).map((e) => {
		if (e === "tomorrow") return {
			label: Z(t.pauseTomorrow),
			preset: e
		};
		let r = e % 60 == 0, i = new Intl.NumberFormat(n, {
			style: "unit",
			unit: r ? "hour" : "minute",
			unitDisplay: "long"
		});
		return {
			label: Z(t.pauseFor, {
				duration: i.format(r ? e / 60 : e),
				minutes: e
			}),
			preset: e
		};
	});
}
function zt(e, t, n) {
	let r = new Date(e);
	return r.getTime() - t < 5184e5 ? Ft(r, t, n) : r.toLocaleString(n, {
		month: "short",
		day: "numeric",
		hour: "numeric",
		minute: "2-digit"
	});
}
var Bt = jt(), X = Bt, Vt = {
	load: X.load,
	loadMore: X.loadMore,
	refresh: X.refresh,
	receive: X.receive,
	receiveChange: X.receiveChange,
	markAsRead: X.markAsRead,
	markAsUnread: X.markAsUnread,
	archive: X.archive,
	unarchive: X.unarchive,
	snooze: X.snooze,
	unsnooze: X.unsnooze,
	delete: X.delete,
	complete: X.complete,
	mute: X.mute,
	unmute: X.unmute,
	pause: X.pause,
	resume: X.resume,
	batch: X.batch,
	markAllAsRead: X.markAllAsRead,
	markAllAsSeen: X.markAllAsSeen,
	archiveAll: X.archiveAll,
	opened: X.opened,
	closed: X.closed,
	open: X.open,
	runAction: X.runAction
};
function Ht(e) {
	X.getSnapshot().url === void 0 && X.sync(e, "initial");
}
var Ut = Bt;
function Wt(e = 6e4) {
	let t = /* @__PURE__ */ new Set(), n = Date.now(), r, i = () => {
		n = Date.now(), t.forEach((e) => e());
	};
	return {
		subscribe(a) {
			return t.add(a), r === void 0 && (n = Date.now(), r = setInterval(i, e)), () => {
				t.delete(a), t.size === 0 && (clearInterval(r), r = void 0);
			};
		},
		getSnapshot: () => n
	};
}
var Gt = Wt();
function Kt(e, t, n) {
	let r = (Y(e) - t) / 1e3, i = new Intl.RelativeTimeFormat(n, { numeric: "auto" });
	for (let [e, t] of [
		["year", 31536e3],
		["month", 2592e3],
		["week", 604800],
		["day", 86400],
		["hour", 3600],
		["minute", 60]
	]) if (Math.abs(r) >= t) return i.format(Math.round(r / t), e);
	return i.format(0, "second");
}
function qt(e, t, n) {
	let r = new Intl.NumberFormat(n);
	return e > t ? `${r.format(t)}+` : r.format(e);
}
var Jt = /* @__PURE__ */ "title.bell.bellNew.bellPaused.all.unread.archived.snoozed.markAllAsRead.archiveAll.moreActions.itemControl.markAsRead.markAsUnread.archive.unarchive.snooze.unsnooze.mute.unmute.muted.delete.select.selectAll.selected.selection.readSelected.unreadSelected.snoozeSelected.unsnoozeSelected.archiveSelected.unarchiveSelected.deleteSelected.clearSelection.showNew.snoozeUntil.snoozedUntil.snoozeLaterToday.snoozeTomorrow.snoozeNextWeek.pause.pauseFor.pauseTomorrow.pausedUntil.resume.showMore.showLess.unreadState.actorsAndOther.actorsAndOthers.empty.emptyUnread.emptyArchived.emptySnoozed.error.retry.categories.allCategories.loading.loadMore.viewAll.announcement".split("."), Yt = Ze("inbox_", Jt), Xt = (e) => Qe("inbox_", Jt, e), Z = Je, Zt = (e) => e.actors.slice(0, 3);
function Qt(e, t) {
	let [n, r] = t.actors;
	if (!(t.actorCount < 2 || !n?.name)) return t.actorCount > 2 ? Z(e.actorsAndOthers, {
		name: n.name,
		count: t.actorCount - 1
	}) : r?.name ? Z(e.actorsAndOther, {
		name: n.name,
		other: r.name
	}) : void 0;
}
// ../js/realtime.ts
var $t = ".inertiaui.inbox.arrived", en = ".inertiaui.inbox.changed", tn = ".inertiaui.announcement.published", nn = 1e3, rn = "inertiaui-inbox";
function an(e, t, n) {
	let r, i = !1, a, o, s = /* @__PURE__ */ new Set(), c = !1, l, u = () => {
		try {
			return r?.();
		} catch {
			return;
		}
	}, d = (t) => {
		let r = G(t) ? e.receive(t.item, t.counts) : void 0;
		r && n(r);
	}, f = (t) => {
		let r = e.onArrival(n);
		try {
			e.receiveChange(t);
		} finally {
			r();
		}
	}, p = (t) => {
		if (!G(t) || typeof t.id != "string") return;
		let { id: r } = t, i = typeof t.context == "string" ? t.context : null, a = setTimeout(() => {
			s.delete(a), e.loadArrival(r, i).then((e) => e && n(e));
		}, Math.random() * nn);
		s.add(a);
	}, m = () => {
		let { announcementsChannel: t } = e.getSnapshot();
		if (o && o.channel === t && o.resolve === r) return;
		o?.stop(), o = void 0;
		let n = t === null ? void 0 : u();
		if (!n || t === null || !r) return;
		let i = n.private(t);
		i.listen(tn, p), o = {
			channel: t,
			resolve: r,
			stop: () => i.stopListening(tn, p)
		};
	}, h = () => {
		g(), m();
	}, g = () => {
		let { channel: t } = e.getSnapshot();
		if (a && a.channel === t && a.resolve === r) return;
		a?.stop(), a = void 0;
		let n = t === null ? void 0 : u();
		if (!n || t === null || !r) return;
		let i = n.private(t);
		i.listen($t, d), i.listen(en, f);
		let o = !1, s = n.connector?.onConnectionChange?.((t) => {
			t === "connected" && o && e.refresh(), o = t !== "connected";
		});
		a = {
			channel: t,
			resolve: r,
			stop() {
				i.stopListening($t, d), i.stopListening(en, f), typeof s == "function" && s();
			}
		};
	}, _ = () => typeof document < "u" && document.visibilityState === "hidden", v = () => {
		clearInterval(l), l = c && !_() ? setInterval(() => void e.refresh(), c) : void 0;
	}, y = () => {
		c && !_() && e.refresh(), v();
	};
	typeof document < "u" && document.addEventListener("visibilitychange", y);
	let b = typeof BroadcastChannel == "function" ? new BroadcastChannel(rn) : void 0;
	b?.addEventListener("message", (t) => {
		let { url: n, user: r, channel: i } = e.getSnapshot(), a = t.data;
		G(a) && n !== void 0 && a.url === n && a.user === r && a.channel === i && e.receiveChange(a);
	});
	let x = e.onSaved(({ change: t, counts: n }) => {
		let { url: r, user: i, channel: a } = e.getSnapshot();
		b?.postMessage({
			change: t,
			counts: n,
			url: r,
			user: i,
			channel: a
		});
	}), S = e.subscribe(h);
	return {
		configure(e) {
			if (e.echo !== void 0) {
				let n = e.echo;
				r = typeof n == "function" ? n : n ? () => n : void 0, r && !i && (i = !0, t.useSocketId(() => u()?.socketId()));
			}
			e.poll !== void 0 && (c = e.poll, v()), h();
		},
		destroy() {
			S(), x(), a?.stop(), a = void 0, o?.stop(), o = void 0, s.forEach((e) => clearTimeout(e)), s.clear(), clearInterval(l), b?.close(), typeof document < "u" && document.removeEventListener("visibilitychange", y);
		}
	};
}
var on = "inertiaui-inbox-", sn = (e) => `${on}${e}`, cn = (e) => e.startsWith(on) ? e.slice(16) : void 0;
function ln(e, t, n) {
	let r = t === "none" || e.announcement || e.quiet === !0 || e.readAt !== null || e.archivedAt !== null ? null : e.toast ?? (t === "all" ? "default" : null);
	if (r === null) return;
	let { title: i, ...a } = un(e, n);
	return {
		title: i,
		options: {
			id: sn(e.id),
			type: r,
			...a
		}
	};
}
function un(e, t) {
	let n = e.actions.length > 0 || e.url === null ? e.actions.map(({ onClick: e, ...t }) => t) : [{
		...t,
		href: e.url
	}];
	return {
		title: e.title,
		description: e.body ?? void 0,
		actions: n,
		icon: e.icon ?? void 0,
		image: e.actor?.avatar
	};
}
// ../js/browserAlerts.ts
var dn = "inertiaui-notifications";
function fn(e) {
	let t = document, n = navigator.locks;
	if (!n) return {
		elected: () => t.visibilityState === "visible",
		stop: () => {}
	};
	let r = !1, i = !1, a, o = (t) => {
		a?.();
		let s = new AbortController(), c = () => {}, l = () => {
			s.abort(), c(), r = !1;
		};
		a = l, n.request(e, t ? { steal: !0 } : { signal: s.signal }, () => {
			if (a === l) return r = !0, new Promise((e) => c = e);
		}).catch((e) => {
			a !== l || i || (r = !1, e instanceof DOMException && e.name === "AbortError" && o(!1));
		});
	}, s = () => {
		t.visibilityState === "visible" && !r && o(!0);
	};
	return t.addEventListener("visibilitychange", s), o(t.visibilityState === "visible"), {
		elected: () => r,
		stop() {
			i = !0, t.removeEventListener("visibilitychange", s), a?.(), a = void 0;
		}
	};
}
async function pn() {
	return typeof Notification == "function" ? Notification.requestPermission() : "denied";
}
var mn;
function hn() {
	if (typeof AudioContext != "function") return;
	mn ??= new AudioContext();
	let e = mn;
	for (let [t, n] of [880, 1320].entries()) {
		let r = e.currentTime + t * .15, i = e.createOscillator(), a = e.createGain();
		i.frequency.value = n, a.gain.setValueAtTime(.2, r), a.gain.exponentialRampToValueAtTime(.001, r + .4), i.connect(a).connect(e.destination), i.start(r), i.stop(r + .4);
	}
}
function gn(e) {
	let t = !1, n = "", r, i, a, o = !1, s, c = !1, l = !1, u, d, f = () => {
		let a = document.title !== i;
		a && (n = document.title);
		let { unread: o } = e.getSnapshot().counts, s = t && o > 0 ? Ye("inbox_title_count", {
			count: qt(o, 99),
			number: o,
			title: n
		}) : n;
		(a || s !== r) && (r = s, document.title !== s && (document.title = s), i = document.title);
	}, p = (e) => {
		e !== t && (t = e, f(), a?.disconnect(), a = void 0, e && typeof MutationObserver == "function" && document.head && (a = new MutationObserver(f), a.observe(document.head, {
			childList: !0,
			subtree: !0,
			characterData: !0
		})));
	}, m = () => {
		let { url: t, counts: n } = e.getSnapshot(), r = o ? n.unread : 0;
		r === s || t === void 0 && s === void 0 || typeof navigator.setAppBadge != "function" || (s = r, (r > 0 ? navigator.setAppBadge(r) : navigator.clearAppBadge()).catch(() => {}));
	}, h = (e) => {
		e !== o && (o = e, m());
	}, g = () => {
		let e = c || l !== !1;
		e && !d && (d = fn(dn)), !e && d && (d.stop(), d = void 0);
	}, _ = (t) => {
		if (typeof Notification != "function" || Notification.permission !== "granted") return;
		let n;
		try {
			n = new Notification(t.title, {
				body: t.body ?? void 0,
				icon: t.actor?.avatar,
				tag: sn(t.id)
			});
		} catch {
			return;
		}
		n.addEventListener("click", () => {
			window.focus(), n.close(), e.open(t);
		});
	}, v = (e) => {
		navigator.userActivation?.hasBeenActive !== !1 && (e === !0 ? hn() : (u?.getAttribute("src") !== e && (u = new Audio(e)), u.currentTime = 0, u.play().catch(() => {})));
	};
	return e.onArrival((e) => {
		d?.elected() && e.quiet !== !0 && e.readAt === null && e.archivedAt === null && (c && document.visibilityState === "hidden" && _(e), l !== !1 && v(l));
	}), e.subscribe(() => {
		t && f(), o && m();
	}), { configure(e) {
		e.titleCount !== void 0 && p(e.titleCount), e.appBadge !== void 0 && h(e.appBadge), c = e.desktopNotifications ?? c, l = e.sound ?? l, g();
	} };
}
// ../js/preferences.ts
var _n = [
	"instant",
	"hourly",
	"daily",
	"weekly"
], vn = [
	"monday",
	"tuesday",
	"wednesday",
	"thursday",
	"friday",
	"saturday",
	"sunday"
], yn = {
	status: "idle",
	channels: [],
	groups: [],
	categories: [],
	notificationHours: null,
	frequencies: _n
}, bn = (e, t) => typeof e == "string" ? e : t, xn = (e) => _n.includes(e), Sn = (e) => typeof e == "string" && /^([01]\d|2[0-3]):[0-5]\d-([01]\d|2[0-3]):[0-5]\d$/.test(e), Cn = (e) => [...e].sort(), wn = (e) => {
	if (!G(e) || !G(e.days)) return null;
	let t = e.days;
	return {
		enabled: e.enabled === !0,
		days: Object.fromEntries(vn.map((e) => [e, Cn(Array.isArray(t[e]) ? t[e].filter(Sn) : [])]))
	};
}, Tn = (e) => {
	let t = Array.isArray(e) ? _n.filter((t) => e.includes(t)) : [];
	return t.length > 0 ? t : _n;
};
function En(e) {
	if (G(e) && Array.isArray(e.channels) && Array.isArray(e.categories)) return {
		channels: e.channels.filter(G).flatMap((e) => typeof e.key == "string" ? [{
			key: e.key,
			label: bn(e.label, e.key),
			globalSwitch: e.globalSwitch === !0,
			enabled: e.enabled !== !1,
			digest: e.digest === !0,
			inbox: e.inbox === !0,
			push: e.push === !0
		}] : []),
		groups: (Array.isArray(e.groups) ? e.groups : []).filter(G).flatMap((e) => typeof e.key == "string" ? [{
			key: e.key,
			label: bn(e.label, e.key),
			description: K(e.description)
		}] : []),
		categories: e.categories.filter(G).flatMap((e) => typeof e.key == "string" ? [{
			key: e.key,
			label: bn(e.label, e.key),
			description: K(e.description),
			group: K(e.group),
			locked: e.locked === !0,
			channels: Object.fromEntries(Object.entries(G(e.channels) ? e.channels : {}).filter((e) => typeof e[1] == "boolean")),
			frequency: xn(e.frequency) ? e.frequency : null
		}] : []),
		notificationHours: wn(e.notificationHours),
		frequencies: Tn(e.frequencies)
	};
}
function Dn(e) {
	let t = new Set(e.groups.map(({ key: e }) => e)), n = e.categories.filter(({ group: e }) => e === null || !t.has(e)), r = e.groups.map((t) => ({
		group: t,
		categories: e.categories.filter((e) => e.group === t.key)
	}));
	return [...n.length > 0 ? [{
		group: null,
		categories: n
	}] : [], ...r.filter(({ categories: e }) => e.length > 0)];
}
var On = (e, t) => e.locked || t.enabled && e.channels[t.key] === !0, kn = (e, t, n) => {
	let r = n.find((e) => e.inbox);
	return !t.push || r === void 0 || r.key === t.key || e.channels[r.key] === void 0 || On(e, r);
}, An = (e, t, n) => On(e, t) && kn(e, t, n), jn = (e, t, n) => e.locked || !t.enabled || !kn(e, t, n), Mn = (e, t) => e.frequency !== null && t.some((n) => n.digest && e.channels[n.key] !== void 0 && An(e, n, t)), Nn = (e, t) => new Intl.DateTimeFormat(t, {
	weekday: "long",
	timeZone: "UTC"
}).format(Date.UTC(2024, 0, 1 + vn.indexOf(e))), Pn = (e) => {
	let [t = "", n = ""] = e.split("-");
	return [t, n];
}, Fn = (e, t) => e.days[t].length > 0 && vn.every((n) => n === t || e.days[n].length === 0);
function In(e, t) {
	let n = vn.indexOf(t);
	for (let t = 1; t < vn.length; t++) {
		let [r] = e.days[vn[(n + vn.length - t) % vn.length]];
		if (r !== void 0) return r;
	}
	return "09:00-17:00";
}
var Ln = 1440, Rn = (e) => Number(e.slice(0, 2)) * 60 + Number(e.slice(3)), zn = (e) => [Math.floor(e / 60) % 24, e % 60].map((e) => String(e).padStart(2, "0")).join(":");
function Bn(e) {
	let t = e.map((e) => Pn(e).map(Rn));
	if (t.length === 0 || t.some(([e, t]) => t <= e)) return;
	let n = Math.max(...t.map(([, e]) => e));
	return n + 120 <= Ln ? `${zn(n + 60)}-${zn(n + 120)}` : void 0;
}
var Vn = (e, t, n) => t?.day === n ? t.ranges : e?.days[n] ?? [], Hn = (e, t, n) => e === null ? [] : vn.map((r) => ({
	day: r,
	name: Nn(r, n),
	ranges: Vn(e, t, r).map(Pn),
	locked: !e.enabled || Fn(e, r),
	canAdd: e.enabled && Bn(e.days[r]) !== void 0
}));
function Un(e, t, n) {
	let { day: r } = n, i = Vn(e, t, r), a;
	switch (n.kind) {
		case "toggle":
			if (!e?.enabled || Fn(e, r)) return;
			a = e.days[r].length > 0 ? [] : [In(e, r)];
			break;
		case "time": {
			let [e, t] = Pn(i[n.index] ?? ""), o = n.field === "start" ? `${n.time}-${t}` : `${e}-${n.time}`;
			return a = i.map((e, t) => t === n.index ? o : e), {
				ranges: a,
				editing: () => ({
					day: r,
					ranges: a
				})
			};
		}
		case "remove":
			a = i.filter((e, t) => t !== n.index);
			break;
		case "add": {
			let t = Bn(i);
			if (!e?.enabled || t === void 0) return;
			a = [...i, t];
		}
	}
	return {
		ranges: a,
		editing: (e) => e?.day === r ? {
			day: r,
			ranges: a
		} : e
	};
}
var Wn = () => {
	try {
		return Intl.DateTimeFormat().resolvedOptions().timeZone;
	} catch {
		return;
	}
}, Gn = (e, t) => e.enabled === t.enabled && vn.every((n) => e.days[n].join() === t.days[n].join()), Kn = (e, t) => typeof e == "object" && typeof t == "object" ? Gn(e, t) : e === t, qn = "*", Jn = "*";
function Yn() {
	let e, t, n, r = 0, i = 0, a = 0, o = {
		channels: [],
		categories: [],
		notificationHours: null
	}, s = /* @__PURE__ */ new Map(), c = /* @__PURE__ */ new Map(), l = /* @__PURE__ */ new Map(), u = yn, d = /* @__PURE__ */ new Set(), f = ({ category: e, channel: t }) => JSON.stringify([e, t]), p = (e, { category: t, channel: n }) => {
		if (t === null) return n === Jn ? e.notificationHours ?? void 0 : e.channels.find(({ key: e }) => e === n)?.enabled;
		let r = e.categories.find(({ key: e }) => e === t);
		return n === qn ? r?.frequency ?? void 0 : r?.channels[n];
	}, m = (e, t, n) => t === qn ? e.frequency !== null && xn(n) ? {
		...e,
		frequency: n
	} : e : e.channels[t] !== void 0 && typeof n == "boolean" ? {
		...e,
		channels: {
			...e.channels,
			[t]: n
		}
	} : e, h = (e, { category: t, channel: n }, r) => t === null ? n === Jn ? e.notificationHours !== null && typeof r == "object" ? {
		...e,
		notificationHours: r
	} : e : typeof r == "boolean" ? {
		...e,
		channels: e.channels.map((e) => e.key === n ? {
			...e,
			enabled: r
		} : e)
	} : e : {
		...e,
		categories: e.categories.map((e) => e.key === t ? m(e, n, r) : e)
	}, g = ({ category: e, channel: t }, n) => e === null ? t === Jn ? {
		notificationHours: n,
		timezone: Wn()
	} : { channels: { [t]: n } } : t === qn ? {
		frequencies: { [e]: n },
		timezone: Wn()
	} : { preferences: { [e]: { [t]: n } } }, _ = (e) => {
		u = {
			...u,
			...e
		}, d.forEach((e) => e());
	}, v = (e = {}) => _({
		...e,
		...[...s.values()].reduce((e, { cell: t, value: n }) => h(e, t, n), o)
	}), y = async (i, c) => {
		let u = r, d = s.get(c).value;
		try {
			let t = En(await e.request("post", `${n}/preferences`, g(i, d)));
			if (u !== r) return;
			o = h(o, i, (t && p(t, i)) ?? d), l.set(c, {
				cell: i,
				at: ++a
			});
		} catch (e) {
			if (u !== r) return;
			t?.(e);
		}
		(Kn(s.get(c)?.value, d) || Kn(s.get(c)?.value, p(o, i))) && s.delete(c), v(), s.has(c) && await y(i, c);
	}, b = (e, t, n) => {
		let i = {
			category: e,
			channel: t
		}, a = f(i);
		s.set(a, {
			cell: i,
			value: n
		}), v();
		let o = c.get(a);
		if (o) return o;
		let l = r, u = y(i, a).finally(() => {
			l === r && c.delete(a);
		});
		return c.set(a, u), u;
	}, x = {
		subscribe(e) {
			return d.add(e), () => d.delete(e);
		},
		getSnapshot: () => u,
		connect(n, r = {}) {
			e = n, t = r.onFailure ?? t;
		},
		async load(t) {
			let s = r, c = ++i, u = a;
			if (n = t, !e || n === void 0) _({ status: "error" });
			else {
				_({ status: "loading" });
				try {
					let t = En(await e.request("get", `${n}/preferences`));
					if (s !== r || c !== i) return;
					if (!t) {
						_({ status: "error" });
						return;
					}
					o = [...l.values()].filter(({ at: e }) => e > u).reduce((e, { cell: t }) => h(e, t, p(o, t)), {
						channels: t.channels,
						categories: t.categories,
						notificationHours: t.notificationHours
					}), v({
						status: "ready",
						groups: t.groups,
						frequencies: t.frequencies
					});
				} catch {
					s === r && c === i && _({ status: "error" });
				}
			}
		},
		set(t, r, i) {
			let a = u.categories.find(({ key: e }) => e === t), o = a?.channels[r];
			return !e || n === void 0 || !a || a.locked || o === void 0 || o === i ? Promise.resolve() : b(t, r, i);
		},
		setChannel(t, r) {
			let i = u.channels.find(({ key: e }) => e === t);
			return !e || n === void 0 || !i?.globalSwitch || i.enabled === r ? Promise.resolve() : b(null, t, r);
		},
		setFrequency(t, r) {
			let i = u.categories.find(({ key: e }) => e === t);
			return !e || n === void 0 || !i || i.frequency === null || i.frequency === r || !u.frequencies.includes(r) ? Promise.resolve() : b(t, qn, r);
		},
		setNotificationHours(t) {
			let r = u.notificationHours;
			if (!e || n === void 0 || r === null) return Promise.resolve();
			let i = vn.map((e) => [e, t.days?.[e] ?? r.days[e]]);
			if (!i.every(([, e]) => Array.isArray(e) && e.every(Sn)) || i.every(([, e]) => e.length === 0)) return Promise.resolve();
			let a = {
				enabled: t.enabled ?? r.enabled,
				days: Object.fromEntries(i.map(([e, t]) => [e, Cn(t)]))
			};
			return Kn(a, r) ? Promise.resolve() : b(null, Jn, a);
		},
		reset(e) {
			r++, i++, o = {
				channels: [],
				categories: [],
				notificationHours: null
			}, s.clear(), c.clear(), l.clear(), n = e, _(yn), d.size > 0 && e !== void 0 && x.load(e);
		}
	};
	return x;
}
var Xn = /* @__PURE__ */ "title.category.toggle.locked.global.globalDescription.frequency.frequencyLabel.frequencyInstant.frequencyHourly.frequencyDaily.frequencyWeekly.pushDevice.pushOff.pushOn.pushTurnOn.pushTurnOff.pushTurningOn.pushTurningOff.pushBlocked.pushHomeScreen.pushInsecure.pushBrave.pushFailed.pushFailedOff.pushRetry.pushDevices.pushDeviceName.pushDeviceUnknown.pushDeviceActive.pushDeviceRemove.pushDeviceRemoveLabel.notificationHours.notificationHoursDescription.notificationHoursStart.notificationHoursEnd.notificationHoursDay.notificationHoursOff.notificationHoursAdd.notificationHoursAddLabel.notificationHoursRemove.notificationHoursRemoveLabel.empty.loading.error.retry".split("."), Zn = Ze("preferences_", Xn), Qn = {
	instant: "frequencyInstant",
	hourly: "frequencyHourly",
	daily: "frequencyDaily",
	weekly: "frequencyWeekly"
}, $n = (e) => Qe("preferences_", Xn, e), er = Yn();
function tr(e, t, n, r) {
	let i = t.some(({ frequency: e }) => e !== null);
	return {
		hasGlobalSwitches: e.some(({ globalSwitch: e }) => e),
		hasFrequencies: i,
		columns: e.length + (i ? 2 : 1),
		frequencyOptions: n.map((e) => ({
			value: e,
			label: Je(r[Qn[e]])
		}))
	};
}
function nr(e, t, n) {
	jn(e, t, n) || er.set(e.key, t.key, !e.channels[t.key]);
}
// ../js/push.ts
var rr = {
	available: !1,
	supported: !1,
	permission: "default",
	subscribed: !1,
	busy: !1,
	reason: null,
	request: null,
	devices: null
};
function ir(e) {
	return !e.available || e.reason === "unsupported" ? null : e.busy ? "busy" : e.reason ?? (e.subscribed ? "on" : "off");
}
function ar(e) {
	let t = ir(e), n = e.request?.action ?? "subscribe", r = n === "unsubscribe";
	switch (t) {
		case null: return null;
		case "off": return {
			state: t,
			text: "pushOff",
			hint: !1,
			button: {
				label: "pushTurnOn",
				action: "subscribe",
				primary: !0
			}
		};
		case "on": return {
			state: t,
			text: "pushOn",
			hint: !1,
			button: {
				label: "pushTurnOff",
				action: "unsubscribe",
				primary: !1
			}
		};
		case "busy": return {
			state: t,
			text: r ? "pushTurningOff" : "pushTurningOn",
			hint: !1,
			button: {
				label: r ? "pushTurnOff" : "pushTurnOn",
				action: n,
				primary: !r
			}
		};
		case "blocked": return {
			state: t,
			text: "pushBlocked",
			hint: !0,
			button: null
		};
		case "home-screen": return {
			state: t,
			text: "pushHomeScreen",
			hint: !0,
			button: null
		};
		case "insecure": return {
			state: t,
			text: "pushInsecure",
			hint: !0,
			button: null
		};
		case "brave": return {
			state: t,
			text: "pushBrave",
			hint: !0,
			button: {
				label: "pushRetry",
				action: n,
				primary: !1
			}
		};
		case "failed": return {
			state: t,
			text: r ? "pushFailedOff" : "pushFailed",
			hint: !0,
			button: {
				label: "pushRetry",
				action: n,
				primary: !1
			}
		};
	}
}
function or(e) {
	return !G(e) || typeof e.publicKey != "string" || e.publicKey === "" || typeof e.worker != "string" || e.worker === "" ? null : {
		publicKey: e.publicKey,
		worker: e.worker,
		subscribed: e.subscribed === !0
	};
}
var sr = (e) => typeof e == "string" && e !== "" ? e : null;
function cr(e) {
	if (G(e) && Array.isArray(e.devices)) return e.devices.flatMap((e) => G(e) && typeof e.id == "number" && typeof e.activeAt == "string" ? [{
		id: e.id,
		browser: sr(e.browser),
		platform: sr(e.platform),
		activeAt: e.activeAt,
		current: e.current === !0
	}] : []);
}
function lr(e) {
	let t = e.replaceAll("-", "+").replaceAll("_", "/"), n = atob(t.padEnd(t.length + (4 - t.length % 4) % 4, "="));
	return Uint8Array.from(n, (e) => e.charCodeAt(0));
}
function ur(e, t) {
	let n = e.options?.applicationServerKey;
	if (!n) return !0;
	let r = new Uint8Array(n);
	return r.length === t.length && r.every((e, n) => e === t[n]);
}
var dr = () => /iPad|iPhone|iPod/.test(navigator.userAgent) || navigator.userAgent.includes("Macintosh") && navigator.maxTouchPoints > 1, fr = () => navigator.standalone === !0 || window.matchMedia?.("(display-mode: standalone)").matches === !0;
function pr() {
	return window.isSecureContext ? navigator.serviceWorker !== void 0 && "PushManager" in window && typeof Notification == "function" ? null : dr() && !fr() ? "home-screen" : "unsupported" : "insecure";
}
var mr = () => "brave" in navigator, hr = () => typeof Notification == "function" ? Notification.permission : "default", gr = (e) => new URL("./", new URL(e, window.location.href)).href;
function _r(e) {
	let t = e.installing ?? e.waiting;
	return e.active || !t ? e.active ? Promise.resolve(e) : Promise.reject(/* @__PURE__ */ Error("The service worker did not install.")) : new Promise((n, r) => {
		let i = () => {
			if (e.active || t.state === "redundant") return t.removeEventListener("statechange", i), e.active ? n(e) : r(/* @__PURE__ */ Error("The service worker did not install."));
		};
		t.addEventListener("statechange", i);
	});
}
function vr() {
	let e, t, n, r, i, a = 0, o = null, s = null, c = "unsupported", l = "default", u = !1, d, f = null, p = !1, m = Promise.resolve(), h = null, g = /* @__PURE__ */ new Set(), _ = null, v = 0, y = rr, b = /* @__PURE__ */ new Set(), x = () => f?.status === "pending", S = () => {
		let e = s !== null, t = c === null, n = {
			available: e,
			supported: t,
			permission: l,
			subscribed: e && t && l === "granted" && u,
			busy: x(),
			reason: c ?? (l === "denied" ? "blocked" : f === null || f.status === "pending" ? null : f.status),
			request: f,
			devices: e ? _ : null
		};
		Object.keys(n).some((e) => n[e] !== y[e]) && (y = n, b.forEach((e) => e()));
	}, C = (e) => {
		let t = m.then(e);
		return m = t.catch(() => {}), t;
	}, w = () => t?.getSnapshot().url, T = async (e) => {
		let t = gr(e.worker), n = await navigator.serviceWorker.getRegistration(t);
		return n?.scope === t ? n : void 0;
	}, E = async (e, t) => {
		let n = new URL(e.worker, window.location.href).href;
		return _r(t?.active?.scriptURL === n ? t : await navigator.serviceWorker.register(n, { scope: gr(e.worker) }));
	}, D = (t, n, r) => t === a ? e.request("post", `${w()}/${n}`, r) : Promise.reject(/* @__PURE__ */ Error("Another user signed in.")), O = async (e, t, n = !1) => {
		let r = await D(e, "push/subscribe", {
			...t.toJSON(),
			...n ? { refresh: !0 } : {}
		});
		if (n && G(r) && r.subscribed === !1) return !1;
		if (!G(r) || r.subscribed !== !0) throw Error("The push endpoint did not save the subscription.");
		return !0;
	}, k = async (e, t, n, r = !1) => {
		let i = lr(n.publicKey), a, o;
		try {
			a = await t.pushManager.getSubscription(), a && !ur(a, i) && (await a.unsubscribe(), a = null), a ??= o = await t.pushManager.subscribe({
				userVisibleOnly: !0,
				applicationServerKey: i
			});
		} catch (e) {
			throw mr() ? Object.assign(/* @__PURE__ */ Error("Brave could not subscribe."), {
				brave: !0,
				cause: e
			}) : e;
		}
		try {
			if (!await O(e, a, r)) return await a.unsubscribe().catch(() => {}), !1;
		} catch (e) {
			throw await o?.unsubscribe().catch(() => {}), e;
		}
		return !0;
	}, A = (e) => G(e) && e.brave === !0 ? "brave" : "failed", j = () => {
		if (p || s === null || c !== null || l !== "granted" || !e) return;
		p = !0;
		let t = a, n = s;
		C(async () => {
			if (t !== a) return;
			let e = await T(n).catch(() => void 0);
			if (!e && !n.subscribed) return;
			let r = () => {
				t === a && (u = !1, S(), P());
			};
			try {
				let i = await E(n, e), a = await i.pushManager.getSubscription();
				if (a && ur(a, lr(n.publicKey))) {
					n.subscribed && !await O(t, a, !0).catch(() => !0) && (await a.unsubscribe().catch(() => {}), r());
					return;
				}
				a && await a.unsubscribe(), n.subscribed && !await k(t, i, n, !0) && r();
			} catch (e) {
				t === a && n.subscribed && (u = !1, f ??= {
					action: "subscribe",
					status: A(e)
				}, S());
			}
		});
	}, M = () => {
		_ = h?.filter(({ id: e }) => !g.has(e)) ?? null, S();
	}, N = async () => {
		if (s === null || !e) return;
		let t = a, n = ++v;
		try {
			let r = cr(await e.request("get", `${w()}/push/devices`));
			t === a && n === v && r && (h = r, M());
		} catch {}
	}, P = () => {
		h !== null && N();
	}, F = () => {
		a++, o = null, s = null, u = !1, d = void 0, f = null, p = !1, m = Promise.resolve(), h = _ = null, g.clear(), v++;
	}, I = () => {
		let e = t.getSnapshot(), n = e.url === void 0 ? void 0 : e.user ?? "";
		n !== i && (i = n, F());
		let r = t.pushSettings();
		r !== o && (o = r, s = or(r), s === null ? (u = !1, d = void 0, f = x() ? f : null) : s.subscribed !== d && (u = d = s.subscribed)), l = hr(), S(), j();
	}, L = () => {
		l = hr(), S(), j();
	}, R = (t) => {
		let r = t.data;
		if (G(r) && r.type === "inertiaui-notifications:shown") {
			let e = typeof r.tag == "string" ? cn(r.tag) : void 0;
			e !== void 0 && n?.(e) && z([sn(e)]);
			return;
		}
		if (!G(r) || r.type !== "inertiaui-notifications:visit") return;
		let i = pe(r.url);
		i !== void 0 && (t.ports[0]?.postMessage(!0), e && xe(i) ? e.visit(i, {}) : window.location.assign(i));
	}, z = async (e, t, n = null) => {
		if (!(s === null || c !== null || e !== null && e.length === 0)) try {
			let r = await T(s);
			if (!r) return;
			let i = (e) => typeof e.timestamp != "number" || t === void 0 || e.timestamp <= t, a = (e) => {
				let t = G(e.data) ? e.data.context : void 0;
				return n === null || t === void 0 || t === n;
			};
			(e === null ? (await r.getNotifications()).filter((e) => cn(e.tag) !== void 0 && i(e) && a(e)) : (await Promise.all(e.map((e) => r.getNotifications({ tag: e })))).flat()).forEach((e) => e.close());
		} catch {}
	}, B = (e) => {
		switch (e.kind) {
			case "item": return e.readAt !== null || e.archivedAt !== null ? z([sn(e.id)]) : Promise.resolve();
			case "items": return e.action === "read" || e.action === "archive" ? z(e.ids.map(sn)) : Promise.resolve();
			case "delete": return z(e.ids.map(sn));
			case "read":
			case "archive": return e.category === null && !(e.kind === "archive" && e.onlyRead) ? z(null, Date.parse(e.before), t?.context() ?? null) : Promise.resolve();
			default: return Promise.resolve();
		}
	};
	return {
		subscribe(e) {
			return b.add(e), () => b.delete(e);
		},
		getSnapshot: () => y,
		connect(i, a, o, s) {
			if (e = i, t) return;
			t = a, n = o, r = s, c = pr(), c === null && (navigator.serviceWorker.addEventListener("message", R), navigator.serviceWorker.startMessages(), navigator.permissions?.query({ name: "notifications" }).then((e) => e.addEventListener("change", L)).catch(() => {}), document.addEventListener("visibilitychange", L));
			let l = (e) => void B(e);
			a.onChange(l), a.onSaved(({ change: e }) => l(e)), a.subscribe(I), I();
		},
		async enable() {
			if (x() || s === null || c !== null || !e) return;
			let t = a, n = s;
			f = {
				action: "subscribe",
				status: "pending"
			}, S(), l = Notification.permission === "default" ? await Notification.requestPermission().catch(hr) : Notification.permission, t === a && (l === "granted" && (p = !0, await C(async () => {
				if (t === a) try {
					await k(t, await E(n, await T(n)), n), t === a && (u = !0, P());
				} catch (e) {
					t === a && (u = !1, f = {
						action: "subscribe",
						status: A(e)
					});
				}
			})), t === a && (f = x() ? null : f, S()));
		},
		async disable() {
			if (x() || s === null || !e) return;
			let t = a, n = s;
			f = {
				action: "unsubscribe",
				status: "pending"
			}, S(), await C(async () => {
				if (t === a) try {
					let e = await (c === null ? await T(n) : void 0)?.pushManager.getSubscription();
					e && (await D(t, "push/unsubscribe", { endpoint: e.endpoint }), await e.unsubscribe().catch(() => {})), t === a && (u = !1, P());
				} catch {
					t === a && (f = {
						action: "unsubscribe",
						status: "failed"
					});
				}
			}), t === a && (f = x() ? null : f, S());
		},
		loadDevices: N,
		async removeDevice(e) {
			if (g.has(e) || !h?.some((t) => t.id === e)) return;
			let t = a;
			g.add(e), M();
			try {
				if (await D(t, `push/devices/${e}/delete`, {}), t !== a) return;
				h = h?.filter((t) => t.id !== e) ?? null, v++;
			} catch (e) {
				if (t !== a) return;
				r?.(e);
			}
			g.delete(e), M();
		},
		close: (e) => z(e.map(sn))
	};
}
var yr = vr();
function br(e, t, n, r) {
	return (e ?? []).filter((e) => !e.current).map((e) => {
		let i = e.browser ?? Je(t.pushDeviceUnknown), a = e.platform === null ? i : Je(t.pushDeviceName, {
			browser: i,
			platform: e.platform
		});
		return {
			id: e.id,
			name: a,
			active: Je(t.pushDeviceActive, { time: Kt(e.activeAt, n, r) }),
			removeLabel: Je(t.pushDeviceRemoveLabel, { device: a })
		};
	});
}
function xr(e) {
	let t = e?.button;
	t && e?.state !== "busy" && (t.action === "subscribe" ? yr.enable() : yr.disable());
}
// ../js/toastStore.ts
var Sr = 1e3;
function Cr({ title: e, description: t }) {
	let n = e.length + (t?.length ?? 0);
	return Math.min(Math.max(2e3 + 60 * n, 5e3), 12e3);
}
function wr(e, t = {}) {
	return typeof t.duration == "function" ? t.duration(e) : e.type === "loading" || e.actions?.some((e) => !e.altText) || e.type === "error" && t.persistentErrors !== !1 ? null : typeof t.duration == "number" ? t.duration : e.type === "warning" ? Math.max(Cr(e), 8e3) : Cr(e);
}
function Tr(e) {
	return (e.type === "error" ? 0 : e.type === "warning" ? 2 : 4) + (e.actions.length > 0 ? 0 : 1);
}
var Er = (e) => e === void 0 || Number.isNaN(e) ? void 0 : Math.min(Math.max(e, 0), 1), Dr = (e) => [...e.action ? [e.action] : [], ...e.actions ?? []], Or = {
	duration: !0,
	persistentErrors: !0,
	durationScale: !0,
	autoDismiss: !0,
	limit: !0,
	overflow: !0,
	dedupe: !0,
	removeDelay: !0
};
function kr(e = {}) {
	let t = {}, n = 0, r = 0, i = [], a = !1, o = /* @__PURE__ */ new Map(), s = /* @__PURE__ */ new Set(), c = /* @__PURE__ */ new Map(), l = /* @__PURE__ */ new Set(), u = [], d = () => {
		a && (a = !1, i = Array.from(o.values(), (e) => e.toast));
		for (let e of l) e();
		let e = u;
		u = [], e.forEach((e) => e());
	}, f = (e, t) => {
		e.toast = t, a = !0;
	}, p = (e, n) => {
		let r = n === void 0 ? wr(e, t) : n;
		return r === null || t.autoDismiss === !1 ? null : Math.round(r * (t.durationScale ?? 1));
	}, m = (e) => {
		e.handle !== void 0 && (clearTimeout(e.handle), e.handle = void 0, e.remaining -= Date.now() - e.startedAt);
	}, h = (e) => {
		let { timer: t } = e;
		if (!t) return;
		let n = (c.get(e.toast.toaster ?? "") ?? 0) > 0, r = e.toast.state === "visible" && s.size === 0 && e.holds.size === 0 && e.toast.pendingAction === void 0 && n;
		r && t.handle === void 0 ? (t.remaining = Math.max(t.remaining, Math.min(Sr, t.duration)), t.startedAt = Date.now(), t.handle = setTimeout(() => E(e.toast.id, "timeout"), t.remaining)) : r || m(t);
	}, g = (e) => {
		e.timer && m(e.timer);
		let { duration: t } = e.toast;
		e.timer = t === null ? void 0 : {
			duration: t,
			remaining: t,
			startedAt: 0
		}, h(e);
	}, _ = (e) => [...o.values()].filter((t) => t.toast.toaster === e.toast.toaster), v = () => Math.max(1, t.limit ?? 5), y = (e) => {
		clearTimeout(e.removal), o.delete(e.toast.id), a = !0;
		let { onRemove: t } = e.toast;
		t && u.push(t);
	}, b = (e, n) => {
		let r = e.toast.state === "queued";
		e.timer &&= (m(e.timer), void 0), f(e, {
			...e.toast,
			state: "closing",
			pendingAction: void 0
		});
		let { onClose: i } = e.toast;
		i && u.push(() => i(n)), r ? y(e) : e.removal = setTimeout(() => {
			y(e), d();
		}, t.removeDelay ?? 200);
	}, x = () => {
		let e = t.overflow === "hide" ? -1 : 1;
		for (let t of o.values()) {
			if (t.toast.state !== "queued") continue;
			let n = _(t), r = n.filter((e) => e.toast.state === "visible").length, i = n.filter((e) => e.toast.state === "queued").sort((t, n) => Tr(t.toast) - Tr(n.toast) || e * (t.sequence - n.sequence));
			for (let e of i) {
				if (r >= v()) break;
				r++, f(e, {
					...e.toast,
					state: "visible"
				}), h(e);
			}
		}
	}, S = (e) => {
		let n = _(e).filter((t) => t !== e && t.toast.state === "visible");
		if (n.length < v()) return "visible";
		if (t.overflow !== "drop-oldest" && t.overflow !== "hide") return "queued";
		let r = n.reduce((e, t) => Tr(t.toast) > Tr(e.toast) ? t : e);
		return t.overflow === "hide" ? (f(r, {
			...r.toast,
			state: "queued"
		}), h(r)) : b(r, "evicted"), "visible";
	}, C = (e, t, n, r, i) => {
		let a = {
			type: n.type ?? "default",
			title: t,
			description: n.description,
			actions: Dr(n)
		};
		return {
			id: e,
			...a,
			duration: p(a, r),
			icon: n.icon,
			image: n.image,
			dismissible: n.dismissible ?? !0,
			position: n.position,
			toaster: n.toaster,
			politeness: n.politeness,
			data: n.data,
			progress: Er(n.progress),
			onClose: n.onClose,
			onRemove: n.onRemove,
			...i
		};
	}, w = (e, n) => {
		let r = n.type ?? "default";
		if (!(t.dedupe === !1 || n.id !== void 0 || r === "loading" || Dr(n).length > 0 || n.data !== void 0)) return [...o.values()].find(({ toast: t }) => t.state !== "closing" && t.actions.length === 0 && t.data === void 0 && t.toaster === n.toaster && t.type === r && t.title === e && t.description === n.description);
	};
	function T(e, t = {}) {
		let i = t.id === void 0 ? void 0 : o.get(t.id);
		if (i && i.toast.state !== "closing") {
			let n = i.toast, r = C(n.id, e, t, t.duration, {
				count: 1,
				revision: n.revision,
				state: n.state
			});
			if (i.requested = t.duration, (r.type !== n.type || r.title !== n.title || r.description !== n.description) && r.revision++, f(i, r), n.onClose) {
				let { onClose: e } = n;
				u.push(() => e("replaced"));
			}
			return g(i), d(), n.id;
		}
		i && y(i);
		let a = w(e, t);
		if (a) return f(a, {
			...a.toast,
			count: a.toast.count + 1,
			revision: a.toast.revision + 1
		}), g(a), d(), a.toast.id;
		let s = t.id ?? `iui-toast-${++n}`, c = {
			toast: C(s, e, t, t.duration, {
				count: 1,
				revision: 1,
				state: "visible"
			}),
			requested: t.duration,
			holds: /* @__PURE__ */ new Set(),
			sequence: ++r
		};
		return o.set(s, c), f(c, {
			...c.toast,
			state: S(c)
		}), g(c), d(), s;
	}
	function E(e, t = "programmatic") {
		let n = e === void 0 ? [...o.values()] : [o.get(e)], r = !1;
		for (let e of n) e && e.toast.state !== "closing" && (b(e, t), r = !0);
		r && (x(), d());
	}
	function D(e, t) {
		let n = o.get(e);
		if (!n || n.toast.state === "closing") return;
		let { title: r, action: i, actions: a, ...s } = t, c = Object.fromEntries(Object.entries(s).filter(([, e]) => e !== void 0)), l = [
			"title",
			"type",
			"description",
			"duration",
			"action",
			"actions"
		].some((e) => e in t), u = {
			...n.toast,
			...c,
			title: r ?? n.toast.title
		};
		"description" in t && (u.description = t.description), t.progress !== void 0 && (u.progress = Er(t.progress)), (i !== void 0 || a !== void 0) && (u.actions = Dr({
			action: i,
			actions: a
		})), "duration" in t && (n.requested = t.duration), l && (u.duration = p(u, n.requested), u.revision++);
		let m = u.toaster !== n.toast.toaster;
		f(n, u), m && u.state === "visible" && f(n, {
			...u,
			state: S(n)
		}), l ? g(n) : m && h(n), m && x(), d();
	}
	let O = {
		subscribe(e) {
			return l.add(e), () => l.delete(e);
		},
		getSnapshot: () => i,
		add: T,
		update: D,
		dismiss: E,
		pause(e = "manual", t) {
			let n = t === void 0 ? void 0 : o.get(t);
			if (t !== void 0) {
				n && !n.holds.has(e) && (n.holds.add(e), h(n), d());
				return;
			}
			let r = s.size === 0;
			s.add(e), r && (o.forEach(h), d());
		},
		resume(e = "manual", t) {
			if (t !== void 0) {
				let n = o.get(t);
				n?.holds.delete(e) && (h(n), d());
			} else s.delete(e) && s.size === 0 && (o.forEach(h), d());
		},
		timer(e) {
			let t = o.get(e)?.timer;
			if (!t) return;
			let n = t.handle !== void 0;
			return {
				duration: t.duration,
				remaining: n ? t.remaining - (Date.now() - t.startedAt) : t.remaining,
				running: n
			};
		},
		setPendingAction(e, t) {
			let n = o.get(e);
			n && n.toast.state !== "closing" && n.toast.pendingAction !== t && (f(n, {
				...n.toast,
				pendingAction: t
			}), h(n), d());
		},
		attach(e) {
			let t = e ?? "";
			c.set(t, (c.get(t) ?? 0) + 1), o.forEach(h), d();
			let n = !0;
			return () => {
				n && (n = !1, c.set(t, (c.get(t) ?? 1) - 1), o.forEach(h), d());
			};
		},
		configure(e) {
			let n = Object.entries(e).filter(([e, t]) => t !== void 0 && e in Or);
			t = {
				...t,
				...Object.fromEntries(n)
			}, e.limit !== void 0 && (x(), d());
		}
	};
	return O.configure(e), O;
}
// ../js/toast.ts
var Q = kr(), Ar = 0;
Q.subscribe(() => Ar++);
var jr = () => Ar, Mr = 0;
function Nr() {
	let e = `scope-${++Mr}:`, t = /* @__PURE__ */ new Map();
	return {
		pause(n = "manual", r) {
			t.set(JSON.stringify([n, r ?? null]), [n, r]), Q.pause(e + n, r);
		},
		resume(n = "manual", r) {
			t.delete(JSON.stringify([n, r ?? null])), Q.resume(e + n, r);
		},
		release() {
			t.forEach(([t, n]) => Q.resume(e + t, n)), t.clear();
		}
	};
}
var Pr = ue, Fr, Ir = "requested", Lr, Rr, zr, Br = ge((e, t) => {
	let n = t.id === void 0 ? void 0 : cn(t.id);
	n !== void 0 && Ut.panelOpen() ? Ut.loadArrival(n).then((e) => e && Qr(e)) : Q.add(e, t);
}), Vr = (e) => Br(_e(e, Pr)), Hr = typeof window < "u", Ur, Wr = [
	403,
	419,
	429,
	"5xx",
	"network"
];
function Gr(e) {
	let t = (t) => {
		let n = e(t);
		return n === void 0 ? "" : Je(n);
	};
	return Object.fromEntries(Wr.map((e) => {
		let n = t(`error_toast_${e}`), r = t(`error_toast_${e}_description`);
		return [e, r === "" ? { title: n } : {
			title: n,
			description: r
		}];
	}));
}
var Kr = Gr((e) => We[e]), qr = () => Fr && {
	...Gr(qe),
	...Fr
};
function Jr(e, t) {
	return (t[e] ?? (e >= 500 ? t["5xx"] : void 0)) || void 0;
}
function Yr(e, t) {
	let { code: n, response: r } = e ?? {};
	if (n === "ERR_NETWORK") return t.network || void 0;
	if (n !== "ERR_HTTP_RESPONSE" || r?.status === void 0) return;
	let { status: i, headers: a } = r;
	if (!(a["x-inertia"] || a["x-inertia-location"] || i === 409 && a["x-inertia-redirect"] || a["x-inertiaui-toasts"])) return Jr(i, t);
}
var Xr = () => ({
	label: Ye("inbox_toast_view"),
	altText: Ye("inbox_toast_view_alt")
}), Zr = (e, { title: t, options: n }, r) => {
	let i = (e, t) => (e ?? void 0) === (t ?? void 0), a = (e) => r.actions.length > 0 ? JSON.stringify([
		e?.label,
		e?.method,
		e?.href
	]) : JSON.stringify([e?.href]), o = n.actions ?? [];
	return i(e.type, n.type) && i(e.title, t) && i(e.description, n.description) && i(e.icon, n.icon) && i(e.image, n.image) && e.actions.length === o.length && o.every((t, n) => a(t) === a(e.actions[n]));
}, Qr = (e) => {
	let t = ln(e, Ir, Xr());
	if (!t) return;
	typeof document < "u" && document.visibilityState === "visible" && yr.close([e.id]);
	let n = Q.getSnapshot().find((e) => e.id === t.options.id && e.state !== "closing");
	n ? Zr(n, t, e) || Q.add(t.title, t.options) : Ut.panelOpen() || Q.add(t.title, t.options);
}, $r = (e) => document.visibilityState === "visible" && Q.getSnapshot().some((t) => t.id === sn(e) && t.state !== "closing"), ei = () => Q.getSnapshot().filter((e) => cn(e.id) !== void 0 && e.pendingAction === void 0).forEach((e) => Q.dismiss(e.id)), ti = (e) => {
	e.kind === "delete" ? e.ids.forEach((e) => Q.dismiss(sn(e))) : e.kind === "update" && Q.update(sn(e.item.id), un(e.item, Xr()));
}, ni = (e) => {
	let t = cn(e);
	t !== void 0 && X.markAsRead(t);
}, ri = (e, t, n) => {
	let r = cn(e);
	return r === void 0 || n.result === void 0 ? void 0 : Ut.completer(r, t);
};
function ii(e, t = {}) {
	if (Pr = t.flashKey ?? Pr, Q.configure(t), Ir = t.inbox?.arrivalToasts ?? Ir, Lr = t.inbox?.onArrival ?? Lr, t.errorToasts !== void 0 && (Fr = t.errorToasts === !1 ? void 0 : t.errorToasts === !0 ? {} : t.errorToasts), Hr) {
		if (!Ur) {
			Ur = e;
			let t = (e) => (t) => {
				let n = qr();
				n && Yr(t, n) || Q.add(e(), { type: "error" });
			};
			X.connect(e, { onFailure: t(() => Ye("inbox_update_failed")) }), er.connect(e, { onFailure: t(() => Ye("preferences_save_failed")) });
			let n = ({ url: e, user: t }) => e === void 0 ? void 0 : t ?? "", r = n(X.getSnapshot()), i = r !== void 0;
			X.subscribe(() => {
				let e = n(X.getSnapshot());
				e !== r && (i && er.reset(X.getSnapshot().url), i ||= e !== void 0, r = e);
			}), ai(e), X.onArrival((e) => Lr?.(e)), X.onChange(ti), Ut.onPanelOpened(ei), Rr = an(Ut, e, Qr), zr = gn(X), yr.connect(e, Ut, $r, t(() => Ye("preferences_push_device_remove_failed")));
		}
		X.connect(Ur, { prop: t.inbox?.prop }), Rr?.configure({
			echo: t.inbox?.echo,
			poll: t.inbox?.poll
		}), zr?.configure(t.inbox ?? {});
	}
}
function ai(e) {
	e.onFlash(Vr), e.onNavigate((e, t) => X.sync(e, t)), e.onRequest((e) => xe(e.url) ? {
		...e.headers,
		[de]: "1"
	} : e.headers), e.onResponse((e) => {
		Vr(ye(e)), Br(ve(e.headers));
	}), e.onError((e) => {
		let t = e?.response;
		t?.headers && Br(ve(t.headers));
		let n = qr(), r = n && Yr(e, n);
		r && Q.add(r.title, {
			type: "error",
			description: r.description
		});
	}), e.onHttpException((e) => {
		let t = qr();
		return t && e.status !== void 0 && !e.headers["x-inertia"] && Jr(e.status, t) ? !1 : void 0;
	});
	let t = () => document.visibilityState === "hidden" ? Q.pause("hidden") : Q.resume("hidden");
	document.addEventListener("visibilitychange", t), t(), window.addEventListener("blur", () => Q.pause("blur")), window.addEventListener("focus", () => Q.resume("blur"));
}
var oi = /* @__PURE__ */ new Map();
function si(e, t) {
	let n = Q.getSnapshot().find((t) => t.id === e), r = n?.actions[t];
	if (!n || !r || n.state === "closing" || n.pendingAction !== void 0) return;
	ni(e);
	let i = ri(e, t, r), a = {}, o = () => {
		r.keepOpen ? Q.setPendingAction(e, void 0) : Q.dismiss(e, "action");
	}, s = Ae(r, n, Ur, (n) => {
		oi.get(e) === a && (oi.delete(e), Q.getSnapshot().find((t) => t.id === e)?.pendingAction === t && (n ? o() : Q.setPendingAction(e, void 0)));
	}, i);
	s === "pending" ? (oi.set(e, a), Q.setPendingAction(e, t)) : s === "done" && o();
}
function ci(e, t, n) {
	let r = Q.getSnapshot().find((t) => t.id === e)?.actions[t];
	if (!r) return;
	let i = be(r), a = ri(e, t, r);
	if (i !== void 0 && Te(r, i, n)) {
		if (Oe(i, r, n, () => ni(e), a), Ce(n)) return;
		r.event && window.dispatchEvent(new CustomEvent(r.event, { detail: r.payload })), r.keepOpen || Q.dismiss(e, "action");
	} else n.preventDefault(), si(e, t);
}
var li = (e, t) => Hr ? Q.add(e, t) : t?.id ?? "", ui = (e) => (t, n) => li(t, {
	...n,
	type: e
}), di = (e, t, n, r) => {
	let { title: i, ...a } = typeof r == "string" ? { title: r } : r;
	return li(i, {
		...n,
		type: t,
		...a,
		id: e
	});
}, fi = (e, t, n, r, i) => {
	r === void 0 ? Q.getSnapshot().some((t) => t.id === e && t.type === "loading") && Q.dismiss(e) : di(e, t, n, typeof r == "function" ? r(i) : r);
}, pi = 0, mi = Object.assign(li, {
	success: ui("success"),
	info: ui("info"),
	warning: ui("warning"),
	error: ui("error"),
	loading: ui("loading"),
	update: (e, t) => Q.update(e, t),
	dismiss: (e) => Q.dismiss(e),
	promise(e, { loading: t, success: n, error: r, ...i }) {
		let a = di(i.id ?? `iui-promise-${++pi}`, "loading", i, t), o = (typeof e == "function" ? e() : e).then((e) => (typeof Response < "u" && e instanceof Response && !e.ok ? fi(a, "error", i, r, e) : fi(a, "success", i, n, e), e), (e) => {
			throw fi(a, "error", i, r, e), e;
		});
		return o.catch(() => {}), {
			id: a,
			unwrap: () => o
		};
	},
	track({ loading: e, success: t, error: n, ...r }, i) {
		let a = i ?? {}, o = r.id ?? `iui-track-${++pi}`, s = !1;
		return {
			...i,
			onStart(t) {
				s = !1, e !== void 0 && di(o, "loading", r, e), a.onStart?.(t);
			},
			onProgress(t) {
				let n = t?.progress;
				e !== void 0 && n !== void 0 && Q.update(o, { progress: n }), a.onProgress?.(t);
			},
			onSuccess(e) {
				s = !0, fi(o, "success", r, t, e), a.onSuccess?.(e);
			},
			onError(e) {
				s = !0, fi(o, "error", r, n, e), a.onError?.(e);
			},
			onFinish(e) {
				s || Q.dismiss(o), a.onFinish?.(e);
			}
		};
	},
	fromHeaders(e) {
		let t = e instanceof Headers ? e.get(de) : e["x-inertiaui-toasts"] ?? e["X-InertiaUI-Toasts"];
		Hr && t && Br(ve({ [de]: t }));
	}
}), hi = ["F8"], gi = [
	"altKey",
	"ctrlKey",
	"metaKey",
	"shiftKey"
], _i = {
	altKey: "toaster_hotkey_alt",
	ctrlKey: "toaster_hotkey_ctrl",
	metaKey: "toaster_hotkey_meta",
	shiftKey: "toaster_hotkey_shift"
}, vi = {
	width: "0",
	height: "0",
	margin: "0",
	padding: "0",
	border: "0",
	overflow: "visible",
	background: "none",
	color: "inherit",
	"pointer-events": "auto"
}, yi = 45, bi = .11;
function xi(e) {
	return e.map((e) => Object.hasOwn(_i, e) ? Ye(_i[e]) : e.replace(/^(Key|Digit)/, "")).join(Ye("toaster_hotkey_separator"));
}
function Si(e, t) {
	let n = e ?? Ye("toaster_label");
	return t.length > 0 ? Ye("toaster_label_with_hotkey", {
		label: n,
		hotkey: xi(t)
	}) : n;
}
function Ci(e, t) {
	return e === void 0 ? Ye("toast_dismiss", { title: t.title }) : Je(e, { title: t.title });
}
function wi(e, t = {}) {
	let n = Me(t, e) ?? qe(`toast_type_${e}`);
	return n === void 0 ? "" : Je(n);
}
function Ti(e, t = {}) {
	let n = wi(e.type, t), r = n ? `${n}: ${e.title}` : e.title, i = [/[.!?…]$/.test(r) ? r : `${r}.`];
	e.description && i.push(e.description);
	for (let t of e.actions) t.altText && i.push(t.altText);
	return i.join(" ");
}
function Ei(e, t) {
	let n = /* @__PURE__ */ new Map();
	for (let r of [...e].reverse()) if (r.state !== "queued") {
		let e = r.position ?? t;
		n.set(e, [...n.get(e) ?? [], r]);
	}
	return ce.filter((e) => n.has(e)).map((e) => [e, n.get(e)]);
}
var Di = 0;
function Oi(e, t, n) {
	let { region: r, host: i } = t, a = ne({
		polite: t.polite,
		assertive: t.assertive
	}), o = /* @__PURE__ */ new Map(), s = /* @__PURE__ */ new Map(), c = /* @__PURE__ */ new Map(), l = ++Di, u = {
		hover: `hover-${l}`,
		focus: `focus-${l}`,
		swipe: `swipe-${l}`
	}, d = null, f = null, p = 0, m = null, h = "pointer", g = null, _ = n().name, v = e.attach(_), y = () => e.getSnapshot().filter((e) => e.toaster === n().name && e.state !== "queued"), b = () => Array.from(r.querySelectorAll("[data-toast-list]")), x = (e) => r.querySelector(`[data-toast-id="${CSS.escape(e)}"]`), S = (e) => e instanceof Element ? e.closest("[data-toast-id]") ?? null : null, C = (e) => e.dataset.state !== "closing", w = () => y().reverse().map((e) => x(e.id)).filter((e) => e !== null && C(e)), T = (e) => (e.querySelector("[data-toast-body]")?.offsetHeight ?? e.offsetHeight) + (e.offsetHeight - e.clientHeight), E = () => {
		let { visibleToasts: e, expand: t } = n();
		for (let n of b()) {
			let r = Array.from(n.querySelectorAll(":scope > [data-toast-id]")).filter(C), i = 0;
			n.dataset.expanded = String(t || n === d || n.contains(document.activeElement)), r.forEach((t, n) => {
				let a = T(t);
				t.style.setProperty("--toast-index", String(n)), t.style.setProperty("--toast-before", `${i}px`), t.style.setProperty("--toast-height", `${a}px`), t.style.zIndex = String(r.length - n), t.dataset.front = String(n === 0), t.dataset.overflow = String(n >= e), t !== g && (delete t.dataset.swipeOut, t.style.removeProperty("--toast-swipe")), i += a;
			}), n.style.setProperty("--toast-count", String(r.length)), n.style.setProperty("--toast-visible", String(Math.max(1, Math.min(r.length, e)))), n.style.setProperty("--toast-front-height", `${r[0] ? T(r[0]) : 0}px`), n.style.setProperty("--toast-heights", `${i}px`);
		}
	}, D = typeof ResizeObserver == "function" ? new ResizeObserver(() => E()) : void 0, O = /* @__PURE__ */ new WeakSet(), k = () => {
		let t = !W(), n = /* @__PURE__ */ new Set();
		for (let r of y()) {
			let i = x(r.id)?.querySelector("[data-toast-progress]"), a = e.timer(r.id);
			if (!i || !a) continue;
			n.add(r.id);
			let o = Math.max(0, a.remaining / a.duration);
			if (!t || typeof i.animate != "function") {
				c.get(r.id)?.animation?.cancel(), c.set(r.id, {
					key: "static",
					bar: i
				}), i.style.transform = `scaleX(${o})`;
				continue;
			}
			let s = a.running ? `run:${Math.round((Date.now() + a.remaining) / 50)}` : `pause:${Math.round(a.remaining)}`, l = c.get(r.id);
			if (l?.key === s && l.bar === i) continue;
			l?.animation?.cancel(), i.style.transform = `scaleX(${o})`;
			let u = a.running ? i.animate([{ transform: `scaleX(${o})` }, { transform: "scaleX(0)" }], {
				duration: a.remaining,
				easing: "linear",
				fill: "forwards"
			}) : void 0;
			c.set(r.id, {
				key: s,
				bar: i,
				animation: u
			});
		}
		for (let [e, t] of c) n.has(e) || (t.animation?.cancel(), c.delete(e));
	}, A = e.subscribe(k), j = () => {
		f = null, e.resume(u.focus);
	}, M = () => {
		let e = w(), t = h === "pointer" ? void 0 : e[Math.min(p, e.length - 1)], n = m;
		j(), t ? t.focus() : n?.isConnected && (m = null, n.focus({ preventScroll: !0 }));
	}, N = () => {
		f && (!f.isConnected || !C(f)) ? M() : r.contains(document.activeElement) || (m = null, j());
	}, P = (t) => {
		t.relatedTarget instanceof HTMLElement && !r.contains(t.relatedTarget) && (m = t.relatedTarget), f = S(t.target), p = f ? w().indexOf(f) : 0, e.pause(u.focus), E();
	}, F = () => void setTimeout(() => {
		N(), E();
	}), I = (t) => {
		h = "keyboard";
		let n = S(t.target);
		t.key === "Escape" && n?.dataset.toastId !== void 0 && n.dataset.dismissible !== "false" && (t.preventDefault(), e.dismiss(n.dataset.toastId, "escape"));
	}, L = (t) => {
		d !== t && (d = t, t ? e.pause(u.hover) : e.resume(u.hover), E());
	}, R = (e) => e instanceof Element ? e.closest("[data-toast-list]") ?? null : null, z = (e) => {
		e.pointerType !== "touch" && L(R(e.target));
	}, B = (e) => {
		e.pointerType !== "touch" && R(e.relatedTarget) === null && L(null);
	}, ee = (e) => {
		let t = e.closest("[data-toast-list]")?.dataset.position ?? "";
		return t.endsWith("right") ? ["right"] : t.endsWith("left") ? ["left"] : ["left", "right"];
	}, V = (e) => {
		h = e.pointerType === "touch" ? "touch" : "pointer";
	}, H = ie(r, {
		edges: (e) => {
			let t = S(e.target);
			return t && t.dataset.dismissible !== "false" && C(t) ? ["left", "right"] : null;
		},
		ignore: "a, button, [data-toast-no-swipe]",
		size: () => yi,
		threshold: 1,
		velocity: bi,
		onStart: ({ target: t }) => {
			let n = S(t);
			if (!n?.isConnected || !C(n)) return !1;
			g = n, n.dataset.swiping = "true", e.pause(u.swipe);
		},
		onMove: ({ edge: e, offset: t }) => {
			let n = ee(g).includes(e) ? t : Math.min(t * .15, 8);
			g.style.setProperty("--toast-swipe", `${e === "left" ? -n : n}px`);
		},
		onEnd: ({ edge: t }, n) => {
			let r = g, i = r.dataset.toastId;
			g = null, delete r.dataset.swiping, e.resume(u.swipe), n && ee(r).includes(t) && i !== void 0 ? (r.dataset.swipeOut = t, e.dismiss(i, "swipe")) : r.style.removeProperty("--toast-swipe");
		}
	}), te = (e) => {
		let t = (t) => {
			t.relatedTarget === e && t.stopImmediatePropagation();
		};
		ae && window.addEventListener("focusout", t, !0), e.focus(), window.removeEventListener("focusout", t, !0);
	}, re = (e) => {
		let { hotkey: t } = n(), i = t.length > 0 && t.every((t) => gi.includes(t) ? e[t] : e.code === t), a = w()[0];
		i && a && (e.preventDefault(), h = "keyboard", document.activeElement instanceof HTMLElement && document.activeElement !== document.body && !r.contains(document.activeElement) && (m = document.activeElement), te(a));
	}, U = [], ae = !1, oe = (e) => e.isConnected && (e instanceof HTMLDialogElement ? e.open && e.matches(":modal") : ae && e.matches(":popover-open")), se = (e) => e instanceof HTMLElement && e !== i && e.hasAttribute("popover") && /^(alert)?dialog$/.test(e.getAttribute("role") ?? ""), ce = (e) => {
		let t = U.indexOf(e);
		t !== -1 && U.splice(t, 1);
	}, le = (e) => {
		let t = Array.from(i?.querySelectorAll("[data-toast-id]") ?? []);
		t.forEach((e) => e.style.transition = "none"), e(), i?.offsetWidth, t.forEach((e) => e.style.removeProperty("transition"));
	}, ue = () => !!i?.isConnected && ae && !i.matches(":popover-open"), de = () => {
		if (i?.isConnected && ae) {
			i.matches(":popover-open") && i.hidePopover();
			try {
				i.showPopover();
			} catch {
				requestAnimationFrame(() => {
					ue() && le(() => i.showPopover());
				});
			}
		}
	}, G = () => {
		if (!i) return;
		let e = [...U].reverse().find(oe) ?? document.body;
		i.parentElement === e ? ue() && de() : le(() => {
			e.append(i), de();
		});
	}, K = (e) => {
		ce(e), e.open && e.matches(":modal") && U.push(e);
	}, fe = (e) => {
		se(e.target) && e.newState === "closed" && (ce(e.target), G());
	}, q = (e) => {
		se(e.target) && e.newState === "open" && (ce(e.target), U.push(e.target), G());
	}, pe = (e) => e.stopPropagation(), me = (e) => {
		e.relatedTarget instanceof Node && r.contains(e.relatedTarget) && e.stopPropagation();
	}, he = (e) => {
		let t = S(e.target);
		e.key === "Escape" && t && r.contains(t) && t.dataset.dismissible !== "false" && e.preventDefault();
	}, ge = (e) => {
		e.addEventListener("pointerdown", pe), e.addEventListener("focusin", pe), e.addEventListener("focusout", me), window.addEventListener("keydown", he, !0), document.addEventListener("beforetoggle", fe, !0), document.addEventListener("toggle", q, !0);
	}, _e = (e) => {
		e.removeEventListener("pointerdown", pe), e.removeEventListener("focusin", pe), e.removeEventListener("focusout", me), window.removeEventListener("keydown", he, !0), document.removeEventListener("beforetoggle", fe, !0), document.removeEventListener("toggle", q, !0);
	}, ve = (e) => {
		let t = e && typeof i?.showPopover == "function";
		if (i && t !== ae) {
			if (ae = t, t) {
				ge(i), i.setAttribute("aria-live", "off"), i.setAttribute("popover", "manual"), Object.entries(vi).forEach(([e, t]) => i.style.setProperty(e, t));
				for (let e of document.querySelectorAll("[popover]")) se(e) && oe(e) && U.push(e);
			} else _e(i), i.matches(":popover-open") && i.hidePopover(), i.removeAttribute("popover"), i.removeAttribute("aria-live"), Object.keys(vi).forEach((e) => i.style.removeProperty(e)), U.splice(0, U.length, ...U.filter((e) => e instanceof HTMLDialogElement));
			G();
		}
	}, ye = i && typeof MutationObserver == "function" ? new MutationObserver((e) => {
		for (let t of e) t.type === "attributes" && t.target instanceof HTMLDialogElement && K(t.target);
		(e.some((e) => e.type === "attributes") || !i.isConnected) && G();
	}) : void 0;
	return i && ye && (document.querySelectorAll("dialog[open]").forEach((e) => K(e)), ye.observe(document.documentElement, {
		subtree: !0,
		childList: !0,
		attributes: !0,
		attributeFilter: ["open"]
	}), G()), ve(n().aboveModals), r.addEventListener("focusin", P), r.addEventListener("focusout", F), r.addEventListener("keydown", I), r.addEventListener("pointerdown", V), r.addEventListener("pointerover", z), r.addEventListener("pointerout", B), document.addEventListener("keydown", re), {
		update() {
			ve(n().aboveModals), n().name !== _ && (v(), _ = n().name, v = e.attach(_));
			let t = y(), { typeLabels: r } = n(), i = !W();
			for (let e of t) {
				if (e.state === "closing") continue;
				o.get(e.id) !== e.revision && (o.set(e.id, e.revision), a.announce(Ti(e, r), e.politeness ?? (e.type === "error" ? "assertive" : "polite")));
				let t = x(e.id);
				t && i && e.count > (s.get(e.id) ?? e.count) && typeof t.animate == "function" && t.animate([
					{ scale: "1" },
					{ scale: "1.03" },
					{ scale: "1" }
				], {
					duration: 300,
					easing: "ease-out"
				}), s.set(e.id, e.count);
				let n = t?.querySelector("[data-toast-body]");
				n && D && !O.has(n) && (O.add(n), D.observe(n));
			}
			for (let e of [o, s]) for (let n of e.keys()) t.some((e) => e.id === n) || e.delete(n);
			N(), f && (p = w().indexOf(f)), g && !g.isConnected && H.cancel(), d && !d.matches(":hover") && (d = null, e.resume(u.hover)), E(), k();
		},
		destroy() {
			r.removeEventListener("focusin", P), r.removeEventListener("focusout", F), r.removeEventListener("keydown", I), r.removeEventListener("pointerdown", V), r.removeEventListener("pointerover", z), r.removeEventListener("pointerout", B), document.removeEventListener("keydown", re), ve(!1), A(), D?.disconnect(), ye?.disconnect(), c.forEach((e) => e.animation?.cancel()), a.destroy(), e.resume(u.hover), e.resume(u.focus), H.cleanup(), v();
		}
	};
}
// src/classes.ts
var ki = "iui-toast rounded-iui-toast border-iui-toast-border bg-iui-toast-surface text-iui-toast-foreground focus-visible:ring-iui-toast-ring border shadow-lg focus-visible:ring-2 focus-visible:outline-hidden", Ai = "flex items-start gap-3 p-4", ji = "flex size-5 shrink-0 items-center justify-center", Mi = {
	default: "text-iui-toast-default",
	info: "text-iui-toast-info",
	success: "text-iui-toast-success",
	warning: "text-iui-toast-warning",
	error: "text-iui-toast-error",
	loading: "text-iui-toast-loading"
}, Ni = "bg-iui-toast-default size-2 rounded-full", Pi = "size-5 rounded-full object-cover", Fi = "size-5 motion-safe:animate-spin", Ii = "text-sm font-medium wrap-break-word", Li = "bg-iui-toast-control-hover text-iui-toast-muted-foreground ms-1.5 inline-block rounded-full px-1.5 text-xs font-medium tabular-nums", Ri = "text-iui-toast-muted-foreground mt-1 text-sm wrap-break-word", zi = "mt-3 flex flex-wrap gap-2", Bi = "rounded-iui-toast focus-visible:ring-iui-toast-ring inline-flex items-center gap-1.5 px-2.5 py-1.5 text-xs font-medium focus-visible:ring-2 focus-visible:outline-hidden aria-disabled:cursor-default aria-disabled:opacity-60", Vi = `${Bi} border-iui-toast-action text-iui-toast-action hover:bg-iui-toast-action/10 border`, Hi = `${Bi} border-iui-toast-border hover:bg-iui-toast-control-hover border`, Ui = "size-3.5 motion-safe:animate-spin", Wi = "rounded-iui-toast text-iui-toast-icon hover:bg-iui-toast-control-hover hover:text-iui-toast-icon-hover focus-visible:ring-iui-toast-ring -m-1 shrink-0 p-1 focus-visible:ring-2 focus-visible:outline-hidden", Gi = "iui-toast-progress", Ki = "bg-iui-toast-control-hover mt-2 h-1.5 overflow-hidden rounded-full", qi = "h-full rounded-full bg-current transition-[width] duration-300 motion-reduce:transition-none", Ji = "rounded-iui-inbox text-iui-inbox-icon hover:bg-iui-inbox-control-hover hover:text-iui-inbox-icon-hover focus-visible:ring-iui-inbox-ring aria-expanded:bg-iui-inbox-control-hover aria-expanded:text-iui-inbox-icon-hover relative inline-flex size-9 items-center justify-center focus-visible:ring-2 focus-visible:outline-hidden", Yi = "bg-iui-inbox-badge text-iui-inbox-badge-foreground absolute -inset-e-0.5 -top-0.5 flex h-4.5 min-w-4.5 items-center justify-center rounded-full px-1 text-[0.6875rem] leading-none font-semibold tabular-nums", Xi = "bg-iui-inbox-badge absolute inset-e-1.5 top-1.5 size-2 rounded-full forced-color-adjust-none forced-colors:bg-[Highlight]", Zi = "iui-inbox-panel border-iui-inbox-border bg-iui-inbox-surface text-iui-inbox-foreground shadow-xl focus-visible:outline-hidden", Qi = "iui-inbox-panel-body flex min-h-0 flex-1 flex-col", $i = "flex items-center justify-between gap-3 px-4 pt-3 pb-1", ea = "border-iui-inbox-border flex flex-wrap-reverse items-stretch border-b pe-4", ta = "iui-inbox-fade border-iui-inbox-border -mb-px flex min-w-0 flex-auto gap-1 overflow-x-auto border-b ps-2.5 pe-8 scrollbar-none", na = "-me-1.5 flex shrink-0 items-center gap-1 py-2 ps-2.5", ra = "text-base font-semibold", ia = "-me-1.5 flex items-center gap-1", aa = "text-iui-inbox-muted-foreground hover:text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring rounded-md px-1.5 py-1 text-xs font-medium focus-visible:ring-2 focus-visible:outline-hidden aria-disabled:pointer-events-none aria-disabled:opacity-50", oa = "border-iui-inbox-border bg-iui-inbox-surface text-iui-inbox-foreground rounded-iui-inbox m-0 w-max min-w-48 border p-1 shadow-lg", sa = "hover:bg-iui-inbox-control-hover focus-visible:bg-iui-inbox-control-hover flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-start text-sm outline-hidden aria-disabled:pointer-events-none aria-disabled:opacity-50", ca = `${sa} ps-8`, la = "text-iui-inbox-muted-foreground flex items-center gap-2 px-2 pt-1.5 pb-1 text-xs font-medium", ua = "text-iui-inbox-icon size-4 shrink-0", da = "bg-iui-inbox-border -mx-1 my-1 h-px", fa = "text-iui-inbox-muted-foreground ms-auto ps-6 tabular-nums", pa = "inline-flex", ma = "bg-iui-inbox-tooltip text-iui-inbox-tooltip-foreground pointer-events-none m-0 flex w-max max-w-xs items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium shadow-md", ha = "inline-block h-4 min-w-4 content-center rounded border border-current/30 px-1 text-center font-sans text-[0.625rem] leading-none opacity-80 [text-box:trim-both_cap_alphabetic]", ga = "bg-iui-inbox-control-hover text-iui-inbox-foreground mx-4 mt-1 mb-2 flex shrink-0 items-center gap-2 rounded-md px-3 py-2 text-xs", _a = "text-iui-inbox-icon size-4 shrink-0", va = "text-iui-inbox-foreground hover:bg-iui-inbox-surface focus-visible:ring-iui-inbox-ring -my-1 -me-1.5 shrink-0 rounded-md px-2 py-1 font-semibold focus-visible:ring-2 focus-visible:outline-hidden", ya = "iui-inbox-fade border-iui-inbox-border flex shrink-0 gap-1 overflow-x-auto border-b ps-2.5 pe-8 scrollbar-none", ba = "text-iui-inbox-muted-foreground hover:text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring aria-selected:border-iui-inbox-accent aria-selected:text-iui-inbox-accent aria-[current=page]:border-iui-inbox-accent aria-[current=page]:text-iui-inbox-accent -mb-px inline-flex items-center gap-1.5 rounded-t-md border-b-2 border-transparent px-1.5 py-2 text-sm font-medium focus-visible:ring-2 focus-visible:outline-hidden focus-visible:ring-inset", xa = "iui-inbox-fade border-iui-inbox-border flex shrink-0 gap-1.5 overflow-x-auto border-b ps-4 pe-8 py-2 scrollbar-none", Sa = "border-iui-inbox-border text-iui-inbox-muted-foreground hover:bg-iui-inbox-control-hover hover:text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring aria-pressed:border-iui-inbox-accent aria-pressed:bg-iui-inbox-accent-subtle aria-pressed:text-iui-inbox-accent aria-[current=page]:border-iui-inbox-accent aria-[current=page]:bg-iui-inbox-accent-subtle aria-[current=page]:text-iui-inbox-accent inline-flex shrink-0 items-center gap-1 rounded-full border px-2.5 py-1 text-xs font-medium focus-visible:ring-2 focus-visible:outline-hidden", Ca = "text-iui-inbox-accent tabular-nums", wa = "bg-iui-inbox-accent-subtle text-iui-inbox-accent rounded-full px-1.5 text-xs/5 tabular-nums", Ta = "min-h-0 flex-1 overflow-y-auto overscroll-contain", Ea = "sticky top-0 z-20 flex h-0 justify-center", Da = "border-iui-inbox-accent bg-iui-inbox-surface text-iui-inbox-accent focus-visible:ring-iui-inbox-ring mt-2 h-fit rounded-full border px-3 py-1 text-xs font-medium shadow-md focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:outline-hidden", Oa = "divide-iui-inbox-border divide-y", ka = "focus-visible:ring-iui-inbox-ring focus-visible:ring-2 focus-visible:ring-inset focus-visible:outline-hidden", Aa = "text-iui-inbox-muted-foreground hover:text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring ms-15 -mt-2 mb-2.5 rounded-md px-1 py-0.5 text-xs font-medium focus-visible:ring-2 focus-visible:outline-hidden", ja = "divide-iui-inbox-border border-iui-inbox-border ms-12 divide-y border-s", Ma = "group/item hover:bg-iui-inbox-control-hover/60 data-[selected=true]:bg-iui-inbox-control-hover/60 has-[[data-inbox-link]:focus-visible]:ring-iui-inbox-ring relative flex flex-wrap gap-3 px-4 py-3 has-[[data-inbox-link]:focus-visible]:ring-2 has-[[data-inbox-link]:focus-visible]:ring-inset", Na = "relative flex shrink-0 self-start", Pa = "bg-iui-inbox-unread ring-iui-inbox-surface absolute end-0 top-0 size-2.5 rounded-full ring-2 forced-color-adjust-none forced-colors:bg-[Highlight]", Fa = "bg-iui-inbox-control-hover text-iui-inbox-icon-hover flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-full text-sm font-medium", Ia = "text-iui-inbox-foreground text-sm wrap-break-word group-data-[read=false]/item:font-semibold", La = "after:absolute after:inset-0 focus-visible:outline-hidden", Ra = "text-iui-inbox-muted-foreground mt-0.5 line-clamp-3 text-sm wrap-break-word", za = "border-iui-inbox-border mt-2 max-h-40 rounded-md border object-cover", Ba = "text-iui-inbox-muted-foreground mt-1 block text-xs", Va = "text-iui-inbox-muted-foreground mt-1 flex items-center gap-1 text-xs", Ha = "text-iui-inbox-muted-foreground mt-1 flex items-center gap-1 text-xs", Ua = "text-iui-inbox-muted-foreground font-normal", Wa = "relative z-10 mt-2 flex flex-wrap gap-2", Ga = "text-iui-inbox-muted-foreground mt-1.5 flex items-center gap-1.5 text-xs", Ka = "isolate flex", qa = "bg-iui-inbox-control-hover text-iui-inbox-icon-hover ring-iui-inbox-surface relative flex size-6 shrink-0 items-center justify-center overflow-hidden rounded-full text-[0.625rem] font-medium ring-2 not-first:-ms-0.5", Ja = "text-iui-inbox-muted-foreground mt-2 flex items-center gap-1.5 text-xs font-medium", Ya = "rounded-md focus-visible:ring-iui-inbox-ring inline-flex items-center gap-1.5 px-2.5 py-1.5 text-xs font-medium focus-visible:ring-2 focus-visible:outline-hidden aria-disabled:cursor-default aria-disabled:opacity-60", Xa = `${Ya} border-iui-inbox-accent text-iui-inbox-accent hover:bg-iui-inbox-accent-subtle border`, Za = `${Ya} border-iui-inbox-border bg-iui-inbox-surface hover:bg-iui-inbox-control-hover border`, Qa = "iui-inbox-controls border-iui-inbox-border z-10 flex shrink-0 items-center gap-0.5 rounded-md opacity-0 group-focus-within/item:opacity-100 group-hover/item:opacity-100 [@media(hover:none)]:opacity-100", $a = "bg-iui-inbox-control-hover absolute inset-0 flex items-center justify-center rounded-full opacity-0 group-hover/item:opacity-100 group-data-[selected=true]/item:opacity-100 in-data-inbox-selecting:opacity-100 has-focus-visible:opacity-100 motion-safe:transition-opacity", eo = "accent-iui-inbox-accent size-4 cursor-pointer", to = "border-iui-inbox-border flex shrink-0 items-center justify-between gap-3 border-t px-4 py-1.5", no = "bg-iui-inbox-surface sticky bottom-0 z-20", ro = "text-iui-inbox-foreground flex items-center gap-2 text-sm font-medium", io = "accent-iui-inbox-accent size-4 cursor-pointer", ao = "flex shrink-0 flex-wrap gap-2 px-4 pt-1 pb-2", oo = "text-iui-inbox-icon hover:bg-iui-inbox-control-hover hover:text-iui-inbox-icon-hover focus-visible:ring-iui-inbox-ring rounded-md p-1.5 focus-visible:ring-2 focus-visible:outline-hidden [@media(hover:hover)]:p-1", so = "text-iui-inbox-muted-foreground flex flex-col items-center gap-3 px-6 py-12 text-center text-sm", co = "text-iui-inbox-icon size-8", lo = "text-iui-inbox-muted-foreground flex justify-center py-3", uo = "relative", fo = "overflow-x-auto", po = "w-full border-collapse text-sm", mo = "text-iui-inbox-muted-foreground px-4 py-2.5 text-start text-xs font-medium", ho = "text-iui-inbox-muted-foreground w-20 px-2 py-2.5 text-center text-xs font-medium sm:w-24", go = "border-iui-inbox-border border-t", _o = "bg-iui-inbox-control-hover/50 px-4 pt-4 pb-2 text-start font-normal", vo = "text-iui-inbox-foreground font-semibold", yo = "min-w-36 px-4 py-3 text-start align-top font-normal", bo = "text-iui-inbox-foreground font-medium", xo = "text-iui-inbox-foreground me-2 font-medium", So = "bg-iui-inbox-control-hover text-iui-inbox-muted-foreground inline-block rounded-full px-2 py-0.5 text-xs font-medium whitespace-nowrap", Co = "text-iui-inbox-muted-foreground mt-0.5 block", wo = "px-2 py-3 text-center align-middle", To = "text-iui-inbox-muted-foreground w-40 px-4 py-2.5 text-start text-xs font-medium", Eo = "px-4 py-3 text-start align-middle", Do = "border-iui-inbox-border border-t px-4 py-3 text-sm", Oo = "min-w-0 grow", ko = "flex flex-wrap items-start justify-between gap-x-6 gap-y-3", Ao = "min-w-0 grow basis-64", jo = "bg-iui-inbox-control-hover text-iui-inbox-foreground mt-2 rounded-md px-3 py-2", Mo = "shrink-0 whitespace-nowrap", No = "mt-4", Po = "text-iui-inbox-muted-foreground text-xs font-medium", Fo = "divide-iui-inbox-border border-iui-inbox-border mt-2 divide-y rounded-md border", Io = "flex items-center justify-between gap-4 px-3 py-2", Lo = "border-iui-inbox-border border-t px-4 py-3 text-sm", Ro = "flex items-start gap-3", zo = "mt-3 flex flex-col gap-3 sm:gap-2", Bo = "flex flex-wrap items-start gap-x-4 gap-y-2", Vo = "text-iui-inbox-foreground flex h-8 w-36 shrink-0 items-center gap-3 font-medium", Ho = "flex min-w-0 grow basis-60 flex-col items-start gap-2", Uo = "flex flex-wrap items-center gap-x-3 gap-y-2", Wo = "text-iui-inbox-muted-foreground flex h-8 items-center", Go = "text-iui-inbox-muted-foreground -ms-2 hover:bg-iui-inbox-control-hover hover:text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring rounded-md px-2 py-1 text-xs font-medium focus-visible:ring-2 focus-visible:outline-hidden disabled:cursor-default disabled:opacity-50 disabled:hover:bg-transparent disabled:hover:text-iui-inbox-muted-foreground", Ko = "text-iui-inbox-muted-foreground flex items-center gap-2 text-xs font-medium", qo = "rounded-iui-inbox border-iui-inbox-border bg-iui-inbox-surface text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring border px-2 py-1 text-sm focus-visible:ring-2 focus-visible:outline-hidden disabled:cursor-default disabled:opacity-50", Jo = "rounded-iui-inbox border-iui-inbox-border bg-iui-inbox-surface text-iui-inbox-foreground focus-visible:ring-iui-inbox-ring min-w-full border px-2 py-1 text-sm focus-visible:ring-2 focus-visible:outline-hidden disabled:cursor-default disabled:opacity-50", Yo = "group/switch bg-iui-inbox-icon aria-checked:bg-iui-inbox-accent focus-visible:ring-iui-inbox-ring focus-visible:ring-offset-iui-inbox-surface relative inline-flex h-5 w-9 shrink-0 items-center rounded-full focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:outline-hidden aria-disabled:cursor-default aria-disabled:opacity-50 forced-colors:border motion-safe:transition-colors", Xo = "bg-iui-inbox-surface ms-0.5 size-4 rounded-full shadow-sm forced-color-adjust-none group-aria-checked/switch:translate-x-4 forced-colors:bg-[ButtonText] forced-colors:group-aria-checked/switch:bg-[Highlight] motion-safe:transition-transform rtl:group-aria-checked/switch:-translate-x-4", Zo = "border-iui-inbox-border text-iui-inbox-accent hover:bg-iui-inbox-control-hover focus-visible:ring-iui-inbox-ring block border-t px-4 py-2.5 text-center text-sm font-medium focus-visible:ring-2 focus-visible:outline-hidden focus-visible:ring-inset", Qo = {
	key: 1,
	viewBox: "0 0 20 20",
	fill: "none",
	stroke: "currentColor",
	"stroke-width": "2",
	"aria-hidden": "true"
}, $o = ["d"], es = {
	key: 2,
	viewBox: "0 0 20 20",
	fill: "currentColor",
	"aria-hidden": "true"
}, ts = ["d"], $ = /* @__PURE__ */ u({
	__name: "Icon",
	props: {
		name: {},
		context: {},
		icons: { default: () => ({}) },
		resolver: {
			type: [Function, null],
			default: void 0
		}
	},
	setup(t) {
		let i = t, s = n(() => Ue(i.name, i.context, i.icons, i.resolver));
		return (t, n) => s.value ? (S(), r(E(s.value), {
			key: 0,
			"aria-hidden": "true"
		})) : i.name === "spinner" ? (S(), a("svg", Qo, [n[0] ||= o("circle", {
			cx: "10",
			cy: "10",
			r: "7",
			opacity: "0.25"
		}, null, -1), o("path", {
			d: A(Fe),
			"stroke-linecap": "round"
		}, null, 8, $o)])) : (S(), a("svg", es, [(S(!0), a(e, null, w(A(Me)(A(ze), i.name), (e) => (S(), a("path", {
			key: e,
			"fill-rule": "evenodd",
			"clip-rule": "evenodd",
			d: e
		}, null, 8, ts))), 128))]));
	}
});
// ../js/inertia.ts
function ns(e, t, n) {
	return {
		onFlash: (t) => void e.on("flash", (e) => t(e.detail.flash)),
		onRequest: (e) => void t.onRequest((t) => ({
			...t,
			headers: e(t)
		})),
		onResponse: (e) => void t.onResponse((t) => (e(t), t)),
		onError: (e) => void t.onError((t) => e(t)),
		onHttpException: (t) => void e.on("httpException", (e) => t(e.detail.response)),
		onNavigate: (t) => {
			let n;
			e.on("navigate", (e) => {
				n = e.detail.visitId, t(e.detail.page.props, e.detail.cached ? "cached" : e.detail.type);
			}), e.on("success", (e) => {
				(e.detail.visitId === void 0 || e.detail.visitId !== n) && t(e.detail.page.props, "visit");
			});
		},
		visit: (t, n) => e.visit(t, n),
		request: async (e, n, r) => {
			let i = await t.getClient().request({
				method: e,
				url: n,
				data: r === void 0 ? void 0 : JSON.stringify(r),
				headers: {
					Accept: "application/json",
					"Content-Type": "application/json",
					"X-Requested-With": "XMLHttpRequest"
				}
			});
			return i.data ? JSON.parse(i.data) : null;
		},
		useSocketId: (e) => n.resolveUsingDefault(() => e() ?? null)
	};
}
// src/notifications.ts
function rs(e) {
	ii(ns(R, L, z), e);
}
// src/Toaster.vue?vue&type=script&setup=true&lang.ts
var is = ["aria-label", "data-toaster"], as = ["data-position"], os = [
	"data-toast-id",
	"data-type",
	"data-state",
	"data-dismissible",
	"aria-busy"
], ss = ["src"], cs = {
	key: 3,
	viewBox: "0 0 20 20",
	fill: "currentColor",
	class: "size-5"
}, ls = ["d"], us = { class: "min-w-0 flex-1" }, ds = {
	key: 0,
	class: "sr-only"
}, fs = ["aria-label", "aria-valuenow"], ps = ["aria-label", "onClick"], ms = /* @__PURE__ */ u({
	__name: "Toaster",
	props: {
		position: { default: "bottom-right" },
		name: { default: void 0 },
		label: { default: void 0 },
		dismissLabel: {
			type: [String, Function],
			default: void 0
		},
		hotkey: { default: () => hi },
		typeLabels: { default: () => ({}) },
		visibleToasts: { default: 3 },
		expand: {
			type: Boolean,
			default: !1
		},
		progress: {
			type: Boolean,
			default: !1
		},
		icons: { default: () => ({}) },
		iconResolver: {
			type: [Function, null],
			default: void 0
		},
		classes: { default: () => ({}) },
		components: { default: () => ({}) },
		aboveModals: {
			type: Boolean,
			default: !0
		}
	},
	setup(s) {
		let u = s, d = B(), f = D(Q.getSnapshot()), p = n(() => Ei(f.value.filter((e) => e.toaster === u.name), u.position)), m = D(), g = C(), k = C(), j = C(), M, F, I = (e) => {
			if (typeof e.icon == "object" || typeof e.icon == "function") return e.icon;
			let t = (t, n) => Ue(t, {
				component: "Toaster",
				part: n,
				toast: e
			}, u.icons, u.iconResolver);
			return (typeof e.icon == "string" ? t(e.icon, "icon") : void 0) ?? t(e.type, "type");
		}, L = (e) => Q.dismiss(e.id, "user"), R = (e, t, n) => ci(e.id, t, n);
		return y(() => {
			rs(), F = Q.subscribe(() => f.value = Q.getSnapshot()), Vr(d.flash), f.value = Q.getSnapshot();
			let e = document.createElement("div");
			e.className = "iui-toaster-host", document.body.append(e), m.value = e;
		}), N(g, (e) => {
			e && !M && (M = Oi(Q, {
				region: e,
				host: m.value,
				polite: k.value,
				assertive: j.value
			}, () => ({
				name: u.name,
				hotkey: u.hotkey,
				typeLabels: u.typeLabels,
				visibleToasts: u.visibleToasts,
				expand: u.expand,
				aboveModals: u.aboveModals
			})), M.update());
		}, { flush: "post" }), x(() => M?.update()), v(() => {
			F?.(), M?.destroy();
		}), b(() => m.value?.remove()), (n, s) => m.value ? (S(), r(t, {
			key: 0,
			to: m.value
		}, [o("section", {
			ref_key: "region",
			ref: g,
			"aria-label": A(Si)(u.label, u.hotkey),
			tabindex: "-1",
			class: "iui-toaster outline-none",
			"data-toaster": u.name
		}, [
			(S(!0), a(e, null, w(p.value, ([t, s]) => (S(), a("ol", {
				key: t,
				role: "list",
				"data-toast-list": "",
				"data-position": t,
				class: "iui-toast-list"
			}, [(S(!0), a(e, null, w(s, (t) => (S(), a("li", {
				key: t.id,
				"data-toast-id": t.id,
				"data-type": t.type,
				"data-state": t.state,
				"data-dismissible": String(t.dismissible),
				"aria-busy": t.type === "loading" || void 0,
				tabindex: "0",
				class: h(A(J)(ki, u.classes.toast))
			}, [o("div", {
				"data-toast-body": "",
				class: h(Ai)
			}, [A(Me)(u.components, t.type) ? (S(), r(E(A(Me)(u.components, t.type)), {
				key: 0,
				toast: t,
				dismiss: () => L(t),
				"run-action": (e, n) => R(t, e, n)
			}, null, 8, [
				"toast",
				"dismiss",
				"run-action"
			])) : T(n.$slots, "toast", {
				toast: t,
				dismiss: () => L(t),
				runAction: (e, n) => R(t, e, n)
			}, () => [
				t.icon === !1 ? i("", !0) : (S(), a("span", {
					key: 0,
					"aria-hidden": "true",
					class: h(A(J)(ji, A(Me)(Mi, t.type) ?? Mi.default, u.classes.icon))
				}, [T(n.$slots, "icon", { toast: t }, () => [t.image ? (S(), a("img", {
					key: 0,
					src: t.image,
					alt: "",
					class: h(Pi)
				}, null, 10, ss)) : I(t) ? (S(), r(E(I(t)), {
					key: 1,
					class: "size-5"
				})) : t.type === "loading" ? (S(), r($, {
					key: 2,
					name: "spinner",
					context: {
						component: "Toaster",
						part: "type",
						toast: t
					},
					icons: u.icons,
					resolver: u.iconResolver,
					class: h(Fi)
				}, null, 8, [
					"context",
					"icons",
					"resolver",
					"class"
				])) : A(Me)(A(Ne), t.type) ? (S(), a("svg", cs, [o("path", {
					"fill-rule": "evenodd",
					"clip-rule": "evenodd",
					d: A(Me)(A(Ne), t.type)
				}, null, 8, ls)])) : (S(), a("span", {
					key: 4,
					class: h(Ni)
				}, null, 2))])], 2)),
				o("div", us, [
					o("p", { class: h(A(J)(Ii, u.classes.title)) }, [
						A(wi)(t.type, u.typeLabels) ? (S(), a("span", ds, O(A(wi)(t.type, u.typeLabels)) + ": ", 1)) : i("", !0),
						c(O(t.title), 1),
						t.count > 1 ? (S(), a("span", {
							key: 1,
							"data-toast-count": "",
							"aria-hidden": "true",
							class: h(Li)
						}, O(A(Ye)("toast_count", { count: t.count })), 3)) : i("", !0)
					], 2),
					t.description ? (S(), a("p", {
						key: 0,
						class: h(A(J)(Ri, u.classes.description))
					}, O(t.description), 3)) : i("", !0),
					t.progress === void 0 ? i("", !0) : (S(), a("div", {
						key: 1,
						role: "progressbar",
						"aria-label": t.title,
						"aria-valuemin": "0",
						"aria-valuemax": "100",
						"aria-valuenow": Math.round(t.progress * 100),
						"data-toast-progressbar": "",
						class: h(Ki)
					}, [o("div", {
						class: h(A(J)(qi, A(Me)(Mi, t.type) ?? Mi.default)),
						style: _({ width: `${t.progress * 100}%` })
					}, null, 6)], 10, fs)),
					t.actions.length > 0 ? (S(), a("div", {
						key: 2,
						class: h(A(J)(zi, u.classes.actions))
					}, [(S(!0), a(e, null, w(t.actions, (e, n) => (S(), r(E(A(be)(e) === void 0 ? "button" : "a"), {
						key: n,
						type: A(be)(e) === void 0 ? "button" : void 0,
						href: A(be)(e),
						target: e.newTab ? "_blank" : void 0,
						rel: e.newTab ? "noopener noreferrer" : void 0,
						"aria-disabled": t.pendingAction !== void 0 || void 0,
						"aria-busy": t.pendingAction === n || void 0,
						"data-toast-action": "",
						class: h(A(J)(n === 0 ? Vi : Hi, u.classes.action)),
						onClick: (e) => R(t, n, e)
					}, {
						default: P(() => [t.pendingAction === n ? (S(), r($, {
							key: 0,
							name: "spinner",
							context: {
								component: "Toaster",
								part: "action",
								toast: t,
								action: e
							},
							icons: u.icons,
							resolver: u.iconResolver,
							class: h(Ui)
						}, null, 8, [
							"context",
							"icons",
							"resolver",
							"class"
						])) : i("", !0), c(" " + O(e.label), 1)]),
						_: 2
					}, 1032, [
						"type",
						"href",
						"target",
						"rel",
						"aria-disabled",
						"aria-busy",
						"class",
						"onClick"
					]))), 128))], 2)) : i("", !0)
				]),
				t.dismissible ? (S(), a("button", {
					key: 1,
					type: "button",
					"aria-label": A(Ci)(u.dismissLabel, t),
					class: h(A(J)(Wi, u.classes.dismiss)),
					onClick: (e) => L(t)
				}, [l($, {
					name: "dismiss",
					context: {
						component: "Toaster",
						part: "dismiss",
						toast: t
					},
					icons: u.icons,
					resolver: u.iconResolver,
					class: "size-4"
				}, null, 8, [
					"context",
					"icons",
					"resolver"
				])], 10, ps)) : i("", !0)
			], void 0, 1)], 2), u.progress && t.duration !== null ? (S(), a("div", {
				key: 0,
				"data-toast-progress": "",
				"aria-hidden": "true",
				class: h(A(J)(Gi, A(Me)(Mi, t.type) ?? Mi.default, u.classes.progress))
			}, null, 2)) : i("", !0)], 10, os))), 128))], 8, as))), 128)),
			o("div", {
				ref_key: "polite",
				ref: k,
				role: "status",
				"aria-live": "polite",
				"aria-atomic": "true",
				class: "sr-only"
			}, null, 512),
			o("div", {
				ref_key: "assertive",
				ref: j,
				"aria-live": "assertive",
				"aria-atomic": "true",
				class: "sr-only"
			}, null, 512)
		], 8, is)], 8, ["to"])) : i("", !0);
	}
}), hs = [
	"all",
	"unread",
	"snoozed",
	"archived"
], gs = {
	all: "empty",
	unread: "emptyUnread",
	snoozed: "emptySnoozed",
	archived: "emptyArchived"
}, _s = (e) => [...hs, ...Object.keys(e)], vs = (e) => _s(e.tabs).filter((t) => rt(t, e.allowedActions));
function ys(e, t, n) {
	return Object.hasOwn(gs, e) ? Z(t[e]) : Object.hasOwn(n, e) ? n[e].label : e;
}
var bs = (e, t) => Z(t[Object.hasOwn(gs, e) ? gs[e] : "empty"]), xs = (e, t, n) => e.map((e) => ({
	filter: e,
	label: ys(e, n, t.tabs),
	selected: t.filter === e,
	count: e === "unread" ? t.counts.unread : null
})), Ss = (e, t) => t.length > 0 ? e.filter((e) => !t.includes(e.id)) : e;
function Cs(e, t) {
	return e.status === "idle" || e.status === "loading" && t === 0 ? "loading" : e.status === "error" ? "error" : t === 0 ? "empty" : "items";
}
function ws(e, t = e.category) {
	ot({
		...e,
		category: t
	}) > 0 && X.markAllAsRead({ category: t });
}
var Ts = (e) => e.filter === "all" && e.allowedActions.includes("archive");
function Es(e, t) {
	e.length > 0 && X.archiveAll({ category: t });
}
function Ds(e, t, n, r) {
	let i = new URL(e, "http://localhost"), a = i.searchParams;
	return a.delete("filter"), a.delete("category"), r !== void 0 && a.delete(r), t !== "all" && a.set("filter", t), n !== null && a.set("category", n), `${i.pathname}${i.search}`;
}
function Os(e, t, n, r) {
	let i = new URL(e, "http://localhost").searchParams, a = i.get("filter");
	return {
		filter: n ?? (a !== null && vs(t).includes(a) ? a : "all"),
		category: r === void 0 ? i.get("category") || null : r
	};
}
var ks = (e, t, n, r) => Z(e.pausedUntil, { time: zt(t, n, r) }), As = (e, t, n) => zt(Lt(e.preset, new Date(t)), t, n);
function js(e, t) {
	let n = !t.includes("snooze") || e === "archived" ? [] : [e === "snoozed" ? {
		action: "unsnooze",
		icon: "unsnooze",
		label: "unsnoozeSelected"
	} : {
		action: "snooze",
		icon: "snooze",
		label: "snoozeSelected"
	}], r = t.includes("archive") ? [e === "archived" ? {
		action: "unarchive",
		icon: "unarchive",
		label: "unarchiveSelected"
	} : {
		action: "archive",
		icon: "archive",
		label: "archiveSelected"
	}] : [], i = t.includes("delete") ? [{
		action: "delete",
		icon: "delete",
		label: "deleteSelected"
	}] : [];
	return [
		{
			action: "read",
			icon: "read",
			label: "readSelected"
		},
		{
			action: "unread",
			icon: "unread",
			label: "unreadSelected"
		},
		...n,
		...r,
		...i
	];
}
var Ms = (e, t, n = /* @__PURE__ */ new Date()) => e ? e(n) : Pt(t, n);
function Ns(e, t, n) {
	let r = e.filter((e) => e !== t);
	return n ? [...r, t] : r;
}
function Ps(e, t, { scroller: n, listed: r }) {
	let i = [], a = (e) => {
		i = e, t(e);
	}, o = n ?? window, s = () => n ? n.scrollTop > 0 : e.getBoundingClientRect().top < 0, c = X.onArrival((t) => {
		let n = e.querySelector(`[data-inbox-id="${CSS.escape(t.id)}"]`) !== null;
		s() && r(t.id) && !n && !i.includes(t.id) && a([...i, t.id]);
	}), l = X.subscribe(() => {
		let e = i.filter(r);
		e.length < i.length && a(e);
	}), u = () => {
		!s() && i.length > 0 && a([]);
	};
	return o.addEventListener("scroll", u, { passive: !0 }), {
		reveal() {
			n ? n.scrollTop = 0 : window.scrollBy({ top: e.getBoundingClientRect().top }), a([]), requestAnimationFrame(() => e.querySelector("[data-inbox-item]")?.focus({ preventScroll: !0 }));
		},
		release() {
			n && (n.scrollTop = 0), i.length > 0 && a([]);
		},
		destroy() {
			c(), l(), o.removeEventListener("scroll", u);
		}
	};
}
var Fs = 1e3, Is = 250;
function Ls(e, t, n = e) {
	let r = /* @__PURE__ */ new Map(), i = /* @__PURE__ */ new Set(), a = [], o, s = () => {
		o = void 0;
		let e = a, n = t().filter((t) => e.includes(t.id));
		a = [], n.length > 0 && X.batch("seen", n);
	}, c = (e) => {
		clearTimeout(r.get(e)), r.delete(e);
	}, l = (e) => {
		r.delete(e);
		let t = e.dataset.inboxId;
		t !== void 0 && e.dataset.seen === "false" && e.isConnected && (u.unobserve(e), i.delete(e), a.push(t), o ??= setTimeout(s, Is));
	}, u = new IntersectionObserver((e) => {
		for (let t of e) {
			let e = t.target, n = t.rootBounds !== null && t.intersectionRect.height >= t.rootBounds.height / 2;
			t.isIntersecting && (t.intersectionRatio >= .5 || n) ? r.set(e, r.get(e) ?? setTimeout(() => l(e), Fs)) : c(e);
		}
	}, {
		root: n,
		threshold: [
			0,
			.5,
			1
		]
	}), d = () => {
		for (let e of i) e.isConnected && e.dataset.seen === "false" || (u.unobserve(e), i.delete(e), c(e));
		for (let t of e.querySelectorAll("[data-inbox-item][data-seen=\"false\"]")) i.has(t) || (i.add(t), u.observe(t));
	}, f = new MutationObserver(d);
	return f.observe(e, {
		childList: !0,
		subtree: !0,
		attributes: !0,
		attributeFilter: ["data-seen"]
	}), d(), { destroy() {
		f.disconnect(), u.disconnect(), r.forEach((e) => clearTimeout(e)), o !== void 0 && (clearTimeout(o), s());
	} };
}
function Rs(e, t) {
	let n = (e.target instanceof Element ? e.target : null)?.closest("[data-inbox-link], [data-inbox-action]"), r = n?.closest("[data-inbox-item]")?.dataset.inboxId, i = r === void 0 ? void 0 : t.find((e) => e.id === r);
	if (!n || !i) return;
	if (!n.hasAttribute("data-inbox-action")) return { item: i };
	let a = n.getAttribute("data-inbox-action"), o = a ? i.actions[Number(a)] : void 0;
	return o ? {
		item: i,
		action: o
	} : void 0;
}
var zs = 160, Bs = [
	"position",
	"box-sizing",
	"inset",
	"top",
	"right",
	"bottom",
	"left",
	"margin",
	"max-width",
	"max-height",
	"height",
	"overflow-x",
	"overflow-y",
	"overscroll-behavior"
];
function Vs(e, t, n) {
	let r, i = null, a, o = t.querySelector("[data-inbox-scroller]"), s = o !== null && typeof ResizeObserver == "function" ? new ResizeObserver(() => {
		o.offsetHeight > 0 && o.querySelector(":scope > [role=\"status\"]") === null && t.style.setProperty("--inbox-list-height", `${o.offsetHeight}px`);
	}) : void 0;
	o !== null && s?.observe(o);
	let c = (e, n) => {
		let r = Number.parseFloat(getComputedStyle(t).getPropertyValue(e));
		return Number.isFinite(r) ? r : n;
	}, l = () => {
		if (!t.matches(":popover-open")) return;
		if (getComputedStyle(t).getPropertyValue("--inbox-layout").trim() === "sheet") {
			a?.(), a = void 0, Bs.forEach((e) => t.style.removeProperty(e)), delete t.dataset.side;
			return;
		}
		let { placement: r } = oe(e, t, {
			placement: n.placement(),
			offset: c("--inbox-gap", 8),
			viewportMargin: c("--inbox-offset", 8),
			anchorPositioning: !1
		});
		t.dataset.side = r.split("-")[0], a ??= H(e, t, l, { keepVisibleWhileFocused: !0 });
	}, u = () => void (a === void 0 && l()), d = (e) => {
		e.newState === "open" && requestAnimationFrame(() => a === void 0 && l());
	}, f = (r) => {
		let i = r.newState === "open";
		i ? (a === void 0 && l(), window.addEventListener("resize", u), t.contains(document.activeElement) || t.focus({ preventScroll: !0 })) : (a?.(), a = void 0, window.removeEventListener("resize", u)), e.setAttribute("aria-expanded", String(i)), n.onToggle(i);
	}, p = (n) => {
		let r = n.relatedTarget;
		r instanceof Node && !t.contains(r) && !e.contains(r) && t.matches(":popover-open") && t.hidePopover();
	};
	return t.addEventListener("beforetoggle", d), t.addEventListener("toggle", f), t.addEventListener("focusout", p), {
		observe(e) {
			let t = e?.closest("[data-inbox-scroller]") ?? null;
			r && t === i || (r?.disconnect(), i = t, r = typeof IntersectionObserver == "function" ? new IntersectionObserver((e) => {
				e.some((e) => e.isIntersecting) && n.onEndReached();
			}, {
				root: t,
				rootMargin: `0px 0px ${zs}px 0px`
			}) : void 0), r?.disconnect(), e && r?.observe(e);
		},
		place: l,
		close() {
			t.matches(":popover-open") && t.hidePopover();
		},
		destroy() {
			r?.disconnect(), s?.disconnect(), a?.(), t.removeEventListener("beforetoggle", d), t.removeEventListener("toggle", f), t.removeEventListener("focusout", p), window.removeEventListener("resize", u);
		}
	};
}
var Hs = {
	j: "next",
	arrowdown: "next",
	k: "previous",
	arrowup: "previous",
	u: "read",
	e: "archive",
	h: "snooze",
	x: "select",
	enter: "open"
}, Us = {
	read: "[data-inbox-toggle-read]",
	archive: "[data-inbox-toggle-archive]",
	snooze: "[data-inbox-snooze]",
	select: "[data-inbox-select]",
	open: "[data-inbox-link]"
};
function Ws(e, t) {
	let n = Hs[e.key.toLowerCase()], r = e.target instanceof HTMLElement ? e.target : null;
	if (!n || !r || e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || r.closest("input:not([type=\"checkbox\"]), textarea, select, [contenteditable]:not([contenteditable=\"false\"]), [role=\"tab\"]")) return;
	let i = [...t.querySelectorAll("[data-inbox-item]")], a = r.closest("[data-inbox-item]"), o = a ? i.indexOf(a) : -1;
	if ((n === "open" || e.key.startsWith("Arrow")) && r !== a && r !== t) return;
	if (n === "next" || n === "previous") {
		let t = i[n === "next" ? o + 1 : o - 1];
		t && (e.preventDefault(), t.focus());
		return;
	}
	let s = a?.querySelector(Us[n]);
	a && s && (e.preventDefault(), s.click());
}
function Gs(e, t = () => e) {
	let n, r = (t) => e.querySelector(`[data-inbox-item][data-inbox-id="${CSS.escape(t)}"]`), i = () => Array.from(e.querySelectorAll("[data-inbox-item]"), (e) => e.dataset.inboxId ?? ""), a = () => {
		let t = document.activeElement, r = t instanceof HTMLElement && e.contains(t) ? t.closest("[data-inbox-item]")?.dataset.inboxId : void 0;
		n = r === void 0 ? void 0 : {
			id: r,
			order: i()
		};
	}, o = (t) => {
		let r = t.target;
		t.relatedTarget instanceof Node && e.contains(t.relatedTarget) || queueMicrotask(() => {
			r.isConnected && !e.contains(document.activeElement) && (n = void 0);
		});
	}, s = typeof MutationObserver == "function" ? new MutationObserver(() => {
		let e = document.activeElement;
		if (n && (e === null || e === document.body)) {
			let { id: e, order: i } = n, a = i.indexOf(e), o = [
				e,
				...i.slice(a + 1),
				...i.slice(0, a).reverse()
			].map(r).find((e) => e !== null);
			(o ?? t())?.focus({ preventScroll: o === void 0 });
		}
		a();
	}) : void 0;
	return e.addEventListener("focusin", a), e.addEventListener("focusout", o), s?.observe(e, {
		childList: !0,
		subtree: !0
	}), () => {
		e.removeEventListener("focusin", a), e.removeEventListener("focusout", o), s?.disconnect();
	};
}
function Ks(e, t, n, r, i = !1) {
	let a = t > 0 ? Z(e.bellNew, {
		count: qt(t, n, r),
		number: t
	}) : Z(e.bell);
	return i ? Z(e.bellPaused, { label: a }) : a;
}
function qs(e) {
	return e.trim().split(/\s+/).slice(0, 2).map((e) => Array.from(e)[0]?.toLocaleUpperCase() ?? "").join("");
}
function Js(e, t, n, r = !1) {
	let i = n.indexOf(t), a = {
		ArrowRight: r ? -1 : 1,
		ArrowLeft: r ? 1 : -1
	}[e];
	return a === void 0 ? e === "Home" ? n[0] : e === "End" ? n.at(-1) : void 0 : n[(i + a + n.length) % n.length];
}
// ../js/overlay.ts
var Ys = () => typeof HTMLElement < "u" && "showPopover" in HTMLElement.prototype, Xs = null;
function Zs(e) {
	let t = null, n = (n) => {
		n && Xs !== t ? (Xs?.hide(), Xs = t) : !n && Xs === t && (Xs = null), e.onOpenChange(n);
	}, r = (t) => {
		let n = e.tooltip();
		if (n) return te(n), W() ? void 0 : V(n, t ? [{ opacity: 0 }, { opacity: 1 }] : [{ opacity: 1 }, { opacity: 0 }], {
			duration: t ? 150 : 75,
			easing: t ? "out" : "in"
		});
	}, i = () => t ??= U({
		...e,
		onOpenChange: n,
		onMount: ({ popover: e }) => () => te(e),
		transition: r
	});
	return {
		native: Ys(),
		onPointerEnter: (e) => {
			e.pointerType !== "touch" && i().onMouseEnter();
		},
		onPointerLeave: () => t?.onMouseLeave(),
		onPointerDown: () => void t?.hide(),
		onFocusIn: (e) => {
			e.target instanceof Element && e.target.matches(":focus-visible") && i().onFocusIn();
		},
		onFocusOut: (e) => t?.onFocusOut(e),
		mount: () => t?.mount(),
		cleanup: () => {
			t?.cleanup(), Xs === t && (Xs = null);
		}
	};
}
// src/Tooltip.vue?vue&type=script&setup=true&lang.ts
var Qs = ["popover"], $s = /* @__PURE__ */ u({
	__name: "Tooltip",
	props: {
		text: {},
		shortcut: {}
	},
	setup(e) {
		let t = C(!1), n = C(), r = C(), o = Zs({
			reference: () => n.value ?? null,
			tooltip: () => r.value ?? null,
			onOpenChange: (e) => t.value = e
		});
		return N(t, async (e) => {
			e && (await m(), o.mount());
		}), v(o.cleanup), (s, l) => (S(), a("span", {
			ref_key: "trigger",
			ref: n,
			class: h(pa),
			onPointerenter: l[0] ||= (...e) => A(o).onPointerEnter && A(o).onPointerEnter(...e),
			onPointerleave: l[1] ||= (...e) => A(o).onPointerLeave && A(o).onPointerLeave(...e),
			onPointerdown: l[2] ||= (...e) => A(o).onPointerDown && A(o).onPointerDown(...e),
			onFocusin: l[3] ||= (...e) => A(o).onFocusIn && A(o).onFocusIn(...e),
			onFocusout: l[4] ||= (...e) => A(o).onFocusOut && A(o).onFocusOut(...e)
		}, [T(s.$slots, "default"), t.value ? (S(), a("span", {
			key: 0,
			ref_key: "panel",
			ref: r,
			role: "tooltip",
			popover: A(o).native ? "manual" : void 0,
			"data-inbox-tooltip": "",
			class: h(ma)
		}, [c(O(e.text) + " ", 1), e.shortcut ? (S(), a("kbd", {
			key: 0,
			class: h(ha)
		}, O(e.shortcut), 3)) : i("", !0)], 10, Qs)) : i("", !0)], 34));
	}
}), ec = ["id"], tc = ["aria-disabled"], nc = [
	"aria-label",
	"aria-expanded",
	"aria-controls"
], rc = [
	"id",
	"aria-label",
	"popover"
], ic = ["aria-disabled"], ac = ["aria-labelledby"], oc = ["id"], sc = ["onClick"], cc = { "aria-live": "polite" }, lc = { class: "min-w-0 flex-1" }, uc = ["aria-labelledby"], dc = [
	"id",
	"aria-selected",
	"aria-controls",
	"tabindex",
	"data-inbox-tab",
	"onClick"
], fc = ["aria-label"], pc = [
	"data-inbox-category",
	"aria-pressed",
	"onClick"
], mc = /* @__PURE__ */ u({
	__name: "InboxHeader",
	props: {
		component: {},
		state: {},
		filter: {},
		category: {},
		items: {},
		labels: {},
		icons: {},
		iconResolver: {
			type: [Function, null],
			default: void 0
		},
		classes: {},
		locale: { default: void 0 },
		maxCount: { default: 99 },
		now: {},
		panel: { default: void 0 },
		href: {
			type: Function,
			default: void 0
		},
		open: {
			type: Boolean,
			default: !0
		}
	},
	setup(t) {
		let s = t, u = j(), f = j(), _ = (e) => Z(s.labels[e]), y = n(() => vs(s.state)), b = n(() => xs(y.value, {
			...s.state,
			filter: s.filter
		}, s.labels)), x = n(() => Object.entries(s.state.categoryFilter)), E = n(() => ot({
			...s.state,
			category: s.category
		})), D = n(() => Ts({
			filter: s.filter,
			allowedActions: s.state.allowedActions
		})), k = n(() => s.filter === "all" || s.filter === "unread"), M = n(() => D.value || s.state.canPause), F = n(() => k.value || M.value), L = (e) => ({
			component: s.component,
			part: e
		}), R = C(), z = C(), B = C(!1), ee = n(() => Rt(s.state.pausePresets, s.labels, s.locale)), V = re({
			reference: () => R.value ?? null,
			popover: () => z.value ?? null,
			position: {
				placement: "bottom-end",
				offset: 4
			},
			menu: !0,
			onOpenChange: (e) => B.value = e
		});
		N(B, async (e) => {
			e && (await m(), V.mount());
		}), N(() => s.open, () => V.close(!1)), v(V.cleanup);
		let H = (e) => void X.pause(Lt(e.preset)), te = (e) => {
			let t = e.currentTarget.closest("[data-inbox-panel], [data-inbox-list]");
			X.resume(), (R.value ?? t)?.focus();
		}, ne = () => ws(s.state, s.category), ie = () => Es(s.items, s.category), U = (e, t) => void X.load(e, t), oe = (e) => {
			let t = ae(e.currentTarget), n = Js(e.key, s.filter, y.value, t);
			n !== void 0 && s.panel && (e.preventDefault(), U(n, s.category), document.getElementById(s.panel.tabId(n))?.focus());
		}, W = n(() => ({
			...s.panel && {
				titleId: s.panel.titleId,
				title: s.panel.title,
				close: s.panel.close
			},
			filter: s.filter,
			category: s.category,
			unread: E.value,
			markAllAsRead: ne,
			canArchiveAll: D.value,
			archiveAll: ie,
			allowedActions: s.state.allowedActions,
			canPause: s.state.canPause,
			pausedUntil: s.state.pausedUntil,
			pauseOptions: ee.value,
			pause: H,
			resume: () => void X.resume()
		}));
		return (n, s) => (S(), a(e, null, [
			T(n.$slots, "header", g(d(W.value)), () => [t.panel || y.value.length > 1 || F.value ? (S(), a("div", {
				key: 0,
				class: h(t.panel ? $i : ea)
			}, [
				t.panel ? (S(), a("h2", {
					key: 0,
					id: t.panel.titleId,
					class: h(ra)
				}, O(t.panel.title), 11, ec)) : i("", !0),
				t.href && y.value.length > 1 ? (S(), a("div", {
					key: 1,
					class: h(ta)
				}, [(S(!0), a(e, null, w(b.value, (e) => (S(), r(A(I), {
					key: e.filter,
					href: t.href(e.filter, t.category),
					"aria-current": e.selected ? "page" : void 0,
					"data-inbox-tab": e.filter,
					class: h(ba)
				}, {
					default: P(() => [T(n.$slots, "tab", p({ ref_for: !0 }, e), () => [c(O(e.label) + " ", 1), e.count !== null && e.count > 0 ? (S(), a("span", {
						key: 0,
						class: h(wa)
					}, O(A(qt)(e.count, t.maxCount, t.locale)), 3)) : i("", !0)])]),
					_: 2
				}, 1032, [
					"href",
					"aria-current",
					"data-inbox-tab",
					"class"
				]))), 128))], 2)) : i("", !0),
				F.value ? (S(), a("div", {
					key: 2,
					class: h(t.panel ? ia : na)
				}, [k.value ? (S(), a("button", {
					key: 0,
					type: "button",
					"data-inbox-read-all": "",
					"aria-disabled": E.value === 0 || void 0,
					class: h(aa),
					onClick: ne
				}, O(_("markAllAsRead")), 11, tc)) : i("", !0), M.value ? (S(), a(e, { key: 1 }, [l($s, { text: _("moreActions") }, {
					default: P(() => [o("button", {
						ref_key: "menuButton",
						ref: R,
						type: "button",
						"data-inbox-menu-button": "",
						"aria-haspopup": "menu",
						"aria-label": _("moreActions"),
						"aria-expanded": B.value ? "true" : "false",
						"aria-controls": B.value ? A(u) : void 0,
						class: h(A(J)(oo, t.classes.control)),
						onClick: s[0] ||= (...e) => A(V).toggle && A(V).toggle(...e),
						onPointerdown: s[1] ||= (...e) => A(V).onPointerDown && A(V).onPointerDown(...e),
						onKeydown: s[2] ||= (...e) => A(V).onKeydown && A(V).onKeydown(...e),
						onFocusout: s[3] ||= (...e) => A(V).onFocusOut && A(V).onFocusOut(...e)
					}, [l($, {
						name: "more",
						context: L("more-actions"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-4"
					}, null, 8, [
						"context",
						"icons",
						"resolver"
					])], 42, nc)]),
					_: 1
				}, 8, ["text"]), B.value ? (S(), a("div", {
					key: 0,
					id: A(u),
					ref_key: "menuElement",
					ref: z,
					role: "menu",
					"aria-label": _("moreActions"),
					popover: A(V).native ? "auto" : void 0,
					"data-inbox-menu": "",
					class: h(oa)
				}, [
					D.value ? (S(), a("button", {
						key: 0,
						type: "button",
						role: "menuitem",
						"data-inbox-archive-all": "",
						"aria-disabled": t.items.length === 0 || void 0,
						class: h(sa),
						onClick: ie
					}, [l($, {
						name: "archive",
						context: L("archive-all"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: h(ua)
					}, null, 8, [
						"context",
						"icons",
						"resolver",
						"class"
					]), c(" " + O(_("archiveAll")), 1)], 10, ic)) : i("", !0),
					D.value && t.state.canPause ? (S(), a("div", {
						key: 1,
						role: "separator",
						class: h(da)
					}, null, 2)) : i("", !0),
					t.state.canPause ? (S(), a("div", {
						key: 2,
						role: "group",
						"aria-labelledby": A(f)
					}, [o("div", {
						id: A(f),
						class: h(la)
					}, [l($, {
						name: "pause",
						context: L("pause"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: h(ua)
					}, null, 8, [
						"context",
						"icons",
						"resolver",
						"class"
					]), c(" " + O(_("pause")), 1)], 10, oc), (S(!0), a(e, null, w(ee.value, (e) => (S(), a("button", {
						key: e.label,
						type: "button",
						role: "menuitem",
						"data-inbox-pause-option": "",
						class: h(ca),
						onClick: (t) => H(e)
					}, [c(O(e.label) + " ", 1), o("span", { class: h(fa) }, O(A(As)(e, t.now, t.locale)), 3)], 10, sc))), 128))], 8, ac)) : i("", !0)
				], 10, rc)) : i("", !0)], 64)) : i("", !0)], 2)) : i("", !0)
			], 2)) : i("", !0)]),
			o("div", cc, [t.state.pausedUntil === null ? i("", !0) : (S(), a("p", {
				key: 0,
				"data-inbox-paused": "",
				class: h(ga)
			}, [
				l($, {
					name: "paused",
					context: L("paused"),
					icons: t.icons,
					resolver: t.iconResolver,
					class: h(_a)
				}, null, 8, [
					"context",
					"icons",
					"resolver",
					"class"
				]),
				o("span", lc, O(A(ks)(t.labels, t.state.pausedUntil, t.now, t.locale)), 1),
				o("button", {
					type: "button",
					"data-inbox-resume": "",
					class: h(va),
					onClick: te
				}, O(_("resume")), 3)
			], 2))]),
			y.value.length > 1 ? (S(), a(e, { key: 0 }, [t.href && n.$slots.header ? (S(), a("div", {
				key: 0,
				class: h(ya)
			}, [(S(!0), a(e, null, w(b.value, (e) => (S(), r(A(I), {
				key: e.filter,
				href: t.href(e.filter, t.category),
				"aria-current": e.selected ? "page" : void 0,
				"data-inbox-tab": e.filter,
				class: h(ba)
			}, {
				default: P(() => [T(n.$slots, "tab", p({ ref_for: !0 }, e), () => [c(O(e.label) + " ", 1), e.count !== null && e.count > 0 ? (S(), a("span", {
					key: 0,
					class: h(wa)
				}, O(A(qt)(e.count, t.maxCount, t.locale)), 3)) : i("", !0)])]),
				_: 2
			}, 1032, [
				"href",
				"aria-current",
				"data-inbox-tab",
				"class"
			]))), 128))], 2)) : t.panel ? (S(), a("div", {
				key: 1,
				role: "tablist",
				"aria-labelledby": t.panel.titleId,
				class: h(ya),
				onKeydown: oe
			}, [(S(!0), a(e, null, w(b.value, (e) => (S(), a("button", {
				id: t.panel.tabId(e.filter),
				key: e.filter,
				type: "button",
				role: "tab",
				"aria-selected": e.selected ? "true" : "false",
				"aria-controls": t.panel.listId,
				tabindex: e.selected ? 0 : -1,
				"data-inbox-tab": e.filter,
				class: h(ba),
				onClick: (n) => U(e.filter, t.category)
			}, [T(n.$slots, "tab", p({ ref_for: !0 }, e), () => [c(O(e.label) + " ", 1), e.count !== null && e.count > 0 ? (S(), a("span", {
				key: 0,
				class: h(wa)
			}, O(A(qt)(e.count, t.maxCount, t.locale)), 3)) : i("", !0)])], 10, dc))), 128))], 42, uc)) : i("", !0)], 64)) : i("", !0),
			x.value.length > 0 ? (S(), a("div", {
				key: 1,
				role: "group",
				"aria-label": _("categories"),
				class: h(xa)
			}, [(S(!0), a(e, null, w([[null, _("allCategories")], ...x.value], ([n, o]) => (S(), a(e, { key: n ?? "" }, [t.href ? (S(), r(A(I), {
				key: 0,
				href: t.href(t.filter, n),
				"data-inbox-category": n ?? "",
				"aria-current": t.category === n ? "page" : void 0,
				class: h(Sa)
			}, {
				default: P(() => [c(O(o) + " ", 1), n !== null && t.state.categoryCounts[n] ? (S(), a("span", {
					key: 0,
					class: h(Ca)
				}, O(A(qt)(t.state.categoryCounts[n], t.maxCount, t.locale)), 3)) : i("", !0)]),
				_: 2
			}, 1032, [
				"href",
				"data-inbox-category",
				"aria-current",
				"class"
			])) : (S(), a("button", {
				key: 1,
				type: "button",
				"data-inbox-category": n ?? "",
				"aria-pressed": t.category === n ? "true" : "false",
				class: h(Sa),
				onClick: (e) => U(t.filter, n)
			}, [c(O(o) + " ", 1), n !== null && t.state.categoryCounts[n] ? (S(), a("span", {
				key: 0,
				class: h(Ca)
			}, O(A(qt)(t.state.categoryCounts[n], t.maxCount, t.locale)), 3)) : i("", !0)], 10, pc))], 64))), 128))], 10, fc)) : i("", !0)
		], 64));
	}
}), hc = [
	"data-read",
	"data-archived",
	"data-selected"
], gc = ["src"], _c = ["checked", "aria-label"], vc = { class: "min-w-0 flex-1" }, yc = {
	key: 0,
	class: "sr-only"
}, bc = {
	key: 1,
	class: "sr-only"
}, xc = ["href"], Sc = ["src"], Cc = ["src"], wc = ["datetime", "title"], Tc = ["id", "aria-label"], Ec = ["onClick"], Dc = ["aria-label"], Oc = [
	"aria-label",
	"aria-expanded",
	"aria-controls"
], kc = ["aria-label"], Ac = ["aria-label"], jc = ["aria-label"], Mc = /* @__PURE__ */ u({
	__name: "NotificationItem",
	props: {
		item: {},
		now: {},
		labels: { default: () => Xt() },
		icons: { default: () => ({}) },
		iconResolver: {
			type: [Function, null],
			default: void 0
		},
		classes: { default: () => ({}) },
		locale: { default: void 0 },
		pendingAction: { default: void 0 },
		snooze: {
			type: Function,
			default: void 0
		},
		allowedActions: { default: () => [
			"snooze",
			"archive",
			"mute"
		] },
		selected: {
			type: Boolean,
			default: !1
		},
		onSelectedChange: {
			type: Function,
			default: void 0
		}
	},
	setup(t) {
		let s = t, u = (e) => ({
			component: "NotificationItem",
			part: e,
			item: s.item
		}), d = n(() => s.item.readAt === null), f = n(() => s.item.archivedAt !== null), p = n(() => s.item.icon ? Ue(s.item.icon, u("media"), s.icons, s.iconResolver) : void 0), g = n(() => new Date(s.item.createdAt).toLocaleString(s.locale, {
			dateStyle: "medium",
			timeStyle: "short"
		})), v = n(() => ct(s.item, s.now)), y = n(() => Qt(s.labels, s.item)), b = n(() => Zt(s.item)), x = () => d.value ? X.markAsRead(s.item) : X.markAsUnread(s.item), T = () => f.value ? X.unarchive(s.item) : X.archive(s.item), k = () => s.item.muted ? X.unmute(s.item) : X.mute(s.item), M = (e) => s.allowedActions.includes(e), F = (e) => Z(s.labels.itemControl, {
			action: Z(e),
			title: s.item.title
		}), I = n(() => M("snooze")), L = j(), R = C(!1), z = D([]), B = C();
		N(I, (e) => {
			e || (R.value = !1);
		});
		let ee = async () => {
			if (v.value) X.unsnooze(s.item);
			else if (R.value = !R.value, R.value) {
				let e = /* @__PURE__ */ new Date();
				z.value = s.snooze ? s.snooze(e) : Pt(s.labels, e), await m(), B.value?.querySelector("button")?.focus();
			}
		}, V = (e) => {
			R.value = !1, X.snooze(s.item, e);
		};
		return (n, s) => (S(), a("div", {
			"data-read": String(!d.value),
			"data-archived": String(f.value),
			"data-selected": t.onSelectedChange ? String(t.selected) : void 0,
			class: h(A(J)(Ma, t.classes.item))
		}, [
			(S(), r(E(t.onSelectedChange ? "label" : "span"), { class: h(A(J)(Na, t.onSelectedChange && "z-10 cursor-pointer")) }, {
				default: P(() => [
					o("span", {
						"aria-hidden": "true",
						class: h(A(J)(Fa, t.classes.media))
					}, [t.item.actor?.avatar ? (S(), a("img", {
						key: 0,
						src: t.item.actor.avatar,
						alt: "",
						class: "size-full object-cover"
					}, null, 8, gc)) : p.value ? (S(), r(E(p.value), {
						key: 1,
						class: "size-5"
					})) : t.item.actor?.name ? (S(), a(e, { key: 2 }, [c(O(A(qs)(t.item.actor.name)), 1)], 64)) : (S(), r($, {
						key: 3,
						name: t.item.announcement ? "announcement" : "notification",
						context: u("media"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-5"
					}, null, 8, [
						"name",
						"context",
						"icons",
						"resolver"
					]))], 2),
					t.onSelectedChange ? (S(), a("span", {
						key: 0,
						class: h($a)
					}, [o("input", {
						type: "checkbox",
						"data-inbox-select": "",
						"aria-keyshortcuts": "X",
						checked: t.selected,
						"aria-label": A(Z)(t.labels.select, { title: t.item.title }),
						class: h(eo),
						onChange: s[0] ||= (e) => t.onSelectedChange(e.target.checked)
					}, null, 42, _c)], 2)) : i("", !0),
					d.value ? (S(), a("span", {
						key: 1,
						"aria-hidden": "true",
						class: h(Pa)
					}, null, 2)) : i("", !0)
				]),
				_: 1
			}, 8, ["class"])),
			o("div", vc, [
				o("p", { class: h(A(J)(Ia, t.classes.title)) }, [
					d.value ? (S(), a("span", yc, O(A(Z)(t.labels.unreadState)) + ": ", 1)) : i("", !0),
					t.item.announcement ? (S(), a("span", bc, O(A(Z)(t.labels.announcement)) + ": ", 1)) : i("", !0),
					t.item.url ? (S(), a("a", {
						key: 2,
						"data-inbox-link": "",
						href: t.item.url,
						class: h(La),
						onClick: s[1] ||= (e) => A(X).open(t.item, e)
					}, O(t.item.title), 11, xc)) : (S(), a(e, { key: 3 }, [c(O(t.item.title), 1)], 64))
				], 2),
				t.item.body ? (S(), a("p", {
					key: 0,
					class: h(A(J)(Ra, t.classes.body))
				}, O(t.item.body), 3)) : i("", !0),
				t.item.image ? (S(), a("img", {
					key: 1,
					src: t.item.image,
					alt: "",
					class: h(za)
				}, null, 10, Sc)) : i("", !0),
				y.value ? (S(), a("p", {
					key: 2,
					"data-inbox-actors": "",
					class: h(A(J)(Ga, t.classes.actors))
				}, [o("span", {
					"aria-hidden": "true",
					class: h(Ka)
				}, [(S(!0), a(e, null, w(b.value, (t, n) => (S(), a("span", {
					key: n,
					style: _({ zIndex: b.value.length - n }),
					class: h(qa)
				}, [t.avatar ? (S(), a("img", {
					key: 0,
					src: t.avatar,
					alt: "",
					class: "size-full object-cover"
				}, null, 8, Cc)) : t.name ? (S(), a(e, { key: 1 }, [c(O(A(qs)(t.name)), 1)], 64)) : i("", !0)], 6))), 128))], 2), c(" " + O(y.value), 1)], 2)) : i("", !0),
				v.value && t.item.snoozedUntil ? (S(), a("p", {
					key: 3,
					"data-inbox-snoozed-until": "",
					"data-allow-mismatch": "",
					class: h(A(J)(Va, t.classes.time))
				}, [l($, {
					name: "snooze",
					context: u("snoozed-until"),
					icons: t.icons,
					resolver: t.iconResolver,
					class: "size-3.5"
				}, null, 8, [
					"context",
					"icons",
					"resolver"
				]), c(" " + O(A(Z)(t.labels.snoozedUntil, { time: A(Ft)(t.item.snoozedUntil, t.now, t.locale) })), 1)], 2)) : (S(), a("time", {
					key: 4,
					datetime: t.item.createdAt,
					title: g.value,
					"data-allow-mismatch": "",
					class: h(A(J)(Ba, t.classes.time))
				}, O(A(Kt)(t.item.createdAt, t.now, t.locale)), 11, wc)),
				t.item.muted ? (S(), a("p", {
					key: 5,
					"data-inbox-muted": "",
					class: h(A(J)(Ha, t.classes.time))
				}, [l($, {
					name: "mute",
					context: u("muted"),
					icons: t.icons,
					resolver: t.iconResolver,
					class: "size-3.5"
				}, null, 8, [
					"context",
					"icons",
					"resolver"
				]), c(" " + O(A(Z)(t.labels.muted)), 1)], 2)) : i("", !0),
				t.item.result === null ? t.item.actions.length > 0 ? (S(), a("div", {
					key: 7,
					class: h(Wa)
				}, [(S(!0), a(e, null, w(t.item.actions, (e, n) => (S(), r(E(A(be)(e) === void 0 ? "button" : "a"), {
					key: n,
					type: A(be)(e) === void 0 ? "button" : void 0,
					href: A(be)(e),
					target: e.newTab ? "_blank" : void 0,
					rel: e.newTab ? "noopener noreferrer" : void 0,
					"aria-disabled": t.pendingAction !== void 0 || void 0,
					"aria-busy": t.pendingAction === n || void 0,
					"data-inbox-action": n,
					class: h(A(J)(n === 0 ? Xa : Za, t.classes.action)),
					onClick: (e) => A(X).runAction(t.item, n, e)
				}, {
					default: P(() => [t.pendingAction === n ? (S(), r($, {
						key: 0,
						name: "spinner",
						context: {
							...u("action"),
							action: e
						},
						icons: t.icons,
						resolver: t.iconResolver,
						class: h(Ui)
					}, null, 8, [
						"context",
						"icons",
						"resolver",
						"class"
					])) : i("", !0), c(" " + O(e.label), 1)]),
					_: 2
				}, 1032, [
					"type",
					"href",
					"target",
					"rel",
					"aria-disabled",
					"aria-busy",
					"data-inbox-action",
					"class",
					"onClick"
				]))), 128))], 2)) : i("", !0) : (S(), a("p", {
					key: 6,
					"data-inbox-result": "",
					class: h(A(J)(Ja, t.classes.result))
				}, [l($, {
					name: "result",
					context: u("result"),
					icons: t.icons,
					resolver: t.iconResolver,
					class: "size-3.5"
				}, null, 8, [
					"context",
					"icons",
					"resolver"
				]), c(" " + O(t.item.result), 1)], 2)),
				R.value && I.value ? (S(), a("div", {
					key: 8,
					id: A(L),
					ref_key: "optionsElement",
					ref: B,
					role: "group",
					"aria-label": A(Z)(t.labels.snoozeUntil),
					"data-inbox-snooze-options": "",
					class: h(Wa)
				}, [(S(!0), a(e, null, w(z.value, (e) => (S(), a("button", {
					key: e.label,
					type: "button",
					"data-inbox-snooze-option": "",
					class: h(A(J)(Za, t.classes.action)),
					onClick: (t) => V(e.until)
				}, [c(O(e.label) + " ", 1), o("span", { class: h(Ua) }, O(A(Ft)(e.until, t.now, t.locale)), 3)], 10, Ec))), 128))], 10, Tc)) : i("", !0)
			]),
			o("div", { class: h(Qa) }, [
				l($s, {
					text: A(Z)(d.value ? t.labels.markAsRead : t.labels.markAsUnread),
					shortcut: "U"
				}, {
					default: P(() => [o("button", {
						type: "button",
						"data-inbox-toggle-read": "",
						"aria-keyshortcuts": "U",
						"aria-label": F(d.value ? t.labels.markAsRead : t.labels.markAsUnread),
						class: h(A(J)(oo, t.classes.control)),
						onClick: x
					}, [l($, {
						name: d.value ? "read" : "unread",
						context: u("toggle-read"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-4"
					}, null, 8, [
						"name",
						"context",
						"icons",
						"resolver"
					])], 10, Dc)]),
					_: 1
				}, 8, ["text"]),
				I.value && !f.value ? (S(), r($s, {
					key: 0,
					text: A(Z)(v.value ? t.labels.unsnooze : t.labels.snooze),
					shortcut: "H"
				}, {
					default: P(() => [o("button", {
						type: "button",
						"data-inbox-snooze": "",
						"aria-keyshortcuts": "H",
						"aria-label": F(v.value ? t.labels.unsnooze : t.labels.snooze),
						"aria-expanded": v.value ? void 0 : R.value ? "true" : "false",
						"aria-controls": v.value || !R.value ? void 0 : A(L),
						class: h(A(J)(oo, t.classes.control)),
						onClick: ee
					}, [l($, {
						name: v.value ? "unsnooze" : "snooze",
						context: u("snooze"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-4"
					}, null, 8, [
						"name",
						"context",
						"icons",
						"resolver"
					])], 10, Oc)]),
					_: 1
				}, 8, ["text"])) : i("", !0),
				t.item.group !== null && M("mute") ? (S(), r($s, {
					key: 1,
					text: A(Z)(t.item.muted ? t.labels.unmute : t.labels.mute)
				}, {
					default: P(() => [o("button", {
						type: "button",
						"data-inbox-mute": "",
						"aria-label": F(t.item.muted ? t.labels.unmute : t.labels.mute),
						class: h(A(J)(oo, t.classes.control)),
						onClick: k
					}, [l($, {
						name: t.item.muted ? "unmute" : "mute",
						context: u("mute"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-4"
					}, null, 8, [
						"name",
						"context",
						"icons",
						"resolver"
					])], 10, kc)]),
					_: 1
				}, 8, ["text"])) : i("", !0),
				M("archive") ? (S(), r($s, {
					key: 2,
					text: A(Z)(f.value ? t.labels.unarchive : t.labels.archive),
					shortcut: "E"
				}, {
					default: P(() => [o("button", {
						type: "button",
						"data-inbox-toggle-archive": "",
						"aria-keyshortcuts": "E",
						"aria-label": F(f.value ? t.labels.unarchive : t.labels.archive),
						class: h(A(J)(oo, t.classes.control)),
						onClick: T
					}, [l($, {
						name: f.value ? "unarchive" : "archive",
						context: u("archive"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-4"
					}, null, 8, [
						"name",
						"context",
						"icons",
						"resolver"
					])], 10, Ac)]),
					_: 1
				}, 8, ["text"])) : i("", !0),
				M("delete") ? (S(), r($s, {
					key: 3,
					text: A(Z)(t.labels.delete)
				}, {
					default: P(() => [o("button", {
						type: "button",
						"data-inbox-delete": "",
						"aria-label": F(t.labels.delete),
						class: h(A(J)(oo, t.classes.control)),
						onClick: s[2] ||= (e) => A(X).delete(t.item)
					}, [l($, {
						name: "delete",
						context: u("delete"),
						icons: t.icons,
						resolver: t.iconResolver,
						class: "size-4"
					}, null, 8, [
						"context",
						"icons",
						"resolver"
					])], 10, jc)]),
					_: 1
				}, 8, ["text"])) : i("", !0)
			], 2)
		], 10, hc));
	}
}), Nc = [
	"data-inbox-id",
	"data-read",
	"data-seen",
	"data-archived",
	"data-announcement"
], Pc = ["aria-expanded", "aria-controls"], Fc = ["id"], Ic = [
	"data-inbox-id",
	"data-read",
	"data-seen",
	"data-archived",
	"data-announcement"
], Lc = /* @__PURE__ */ u({
	__name: "ItemGroup",
	props: {
		group: {},
		now: {},
		labels: {},
		icons: {},
		iconResolver: { type: [Function, null] },
		classes: {},
		locale: {},
		pendingActions: {},
		snooze: { type: Function },
		allowedActions: {},
		selected: {},
		select: { type: Function }
	},
	setup(t) {
		let n = t, r = (e) => ({
			item: e,
			now: n.now,
			labels: n.labels,
			icons: n.icons,
			iconResolver: n.iconResolver,
			classes: n.classes,
			locale: n.locale,
			pendingAction: n.pendingActions[e.id],
			snooze: n.snooze,
			allowedActions: n.allowedActions,
			selected: n.selected?.includes(e.id) ?? !1,
			onSelectedChange: n.select ? (t) => n.select(e.id, t) : void 0
		}), s = C(!1), c = j();
		return N(() => n.group.others.length === 0, (e) => {
			e && (s.value = !1);
		}), (t, u) => (S(), a("li", {
			key: n.group.item.id,
			tabindex: "-1",
			"data-inbox-item": "",
			"data-inbox-id": n.group.item.id,
			"data-read": String(n.group.item.readAt !== null),
			"data-seen": String(n.group.item.seenAt !== null),
			"data-archived": String(n.group.item.archivedAt !== null),
			"data-announcement": n.group.item.announcement ? "true" : void 0,
			class: h(ka)
		}, [T(t.$slots, "item", g(d(r(n.group.item))), () => [l(Mc, g(d(r(n.group.item))), null, 16)]), n.group.others.length > 0 ? (S(), a(e, { key: 0 }, [o("button", {
			type: "button",
			"data-inbox-group-toggle": "",
			"aria-expanded": s.value ? "true" : "false",
			"aria-controls": s.value ? A(c) : void 0,
			class: h(Aa),
			onClick: u[0] ||= (e) => s.value = !s.value
		}, O(s.value ? A(Z)(n.labels.showLess) : A(Z)(n.labels.showMore, { count: n.group.others.length })), 11, Pc), s.value ? (S(), a("ul", {
			key: 0,
			id: A(c),
			role: "list",
			class: h(ja)
		}, [(S(!0), a(e, null, w(n.group.others, (e) => (S(), a("li", {
			key: e.id,
			tabindex: "-1",
			"data-inbox-item": "",
			"data-inbox-id": e.id,
			"data-read": String(e.readAt !== null),
			"data-seen": String(e.seenAt !== null),
			"data-archived": String(e.archivedAt !== null),
			"data-announcement": e.announcement ? "true" : void 0,
			class: h(ka)
		}, [T(t.$slots, "item", p({ ref_for: !0 }, r(e)), () => [l(Mc, p({ ref_for: !0 }, r(e)), null, 16)])], 10, Ic))), 128))], 10, Fc)) : i("", !0)], 64)) : i("", !0)], 10, Nc));
	}
}), Rc = ["aria-label"], zc = [
	"checked",
	"indeterminate",
	"aria-label"
], Bc = { "aria-live": "polite" }, Vc = [
	"data-inbox-batch",
	"aria-label",
	"title",
	"aria-expanded",
	"aria-controls",
	"onClick"
], Hc = ["aria-label", "title"], Uc = ["id", "aria-label"], Wc = ["onClick"], Gc = /* @__PURE__ */ u({
	__name: "SelectionBar",
	props: /*@__PURE__*/ f({
		component: {},
		items: {},
		filter: {},
		allowedActions: {},
		now: {},
		labels: {},
		icons: {},
		iconResolver: { type: [Function, null] },
		classes: {},
		locale: {},
		snooze: { type: Function }
	}, {
		selected: { required: !0 },
		selectedModifiers: {}
	}),
	emits: ["update:selected"],
	setup(t) {
		let r = t, s = M(t, "selected"), u = j(), d = (e) => Z(r.labels[e]), f = n(() => r.items.filter((e) => s.value.includes(e.id))), p = n(() => f.value.length === r.items.length), g = n(() => js(r.filter, r.allowedActions)), _ = D(null), v = C();
		N(() => f.value.length === 0, (e) => {
			e && (_.value = null);
		});
		let y = (e, t) => {
			let n = f.value;
			s.value = [], X.batch(e, n, t);
		}, b = async () => {
			_.value = _.value ? null : Ms(r.snooze, r.labels), _.value && (await m(), v.value?.querySelector("button")?.focus());
		}, x = (e) => {
			_.value = null, y("snooze", e);
		};
		return (n, r) => (S(), a(e, null, [f.value.length > 0 ? (S(), a("div", {
			key: 0,
			role: "group",
			"aria-label": d("selection"),
			"data-inbox-selection": "",
			class: h(to)
		}, [o("div", { class: h(ro) }, [o("input", {
			type: "checkbox",
			"data-inbox-select-all": "",
			checked: p.value,
			indeterminate: !p.value,
			"aria-label": d("selectAll"),
			class: h(io),
			onChange: r[0] ||= (e) => s.value = p.value ? [] : t.items.map((e) => e.id)
		}, null, 42, zc), o("span", Bc, O(A(Z)(t.labels.selected, { count: f.value.length })), 1)], 2), o("div", { class: h(ia) }, [(S(!0), a(e, null, w(g.value, (e) => (S(), a("button", {
			key: e.action,
			type: "button",
			"data-inbox-batch": e.action,
			"aria-label": d(e.label),
			title: d(e.label),
			"aria-expanded": e.action === "snooze" ? _.value ? "true" : "false" : void 0,
			"aria-controls": e.action === "snooze" && _.value ? A(u) : void 0,
			class: h(A(J)(oo, t.classes.control)),
			onClick: (t) => e.action === "snooze" ? b() : y(e.action)
		}, [l($, {
			name: e.icon,
			context: {
				component: t.component,
				part: "selection",
				action: e.action
			},
			icons: t.icons,
			resolver: t.iconResolver,
			class: "size-4"
		}, null, 8, [
			"name",
			"context",
			"icons",
			"resolver"
		])], 10, Vc))), 128)), o("button", {
			type: "button",
			"data-inbox-clear-selection": "",
			"aria-label": d("clearSelection"),
			title: d("clearSelection"),
			class: h(A(J)(oo, t.classes.control)),
			onClick: r[1] ||= (e) => s.value = []
		}, [l($, {
			name: "dismiss",
			context: {
				component: t.component,
				part: "clear-selection"
			},
			icons: t.icons,
			resolver: t.iconResolver,
			class: "size-4"
		}, null, 8, [
			"context",
			"icons",
			"resolver"
		])], 10, Hc)], 2)], 10, Rc)) : i("", !0), _.value ? (S(), a("div", {
			key: 1,
			id: A(u),
			ref_key: "choicesElement",
			ref: v,
			role: "group",
			"aria-label": d("snoozeUntil"),
			"data-inbox-batch-snooze-options": "",
			class: h(ao)
		}, [(S(!0), a(e, null, w(_.value, (e) => (S(), a("button", {
			key: e.label,
			type: "button",
			"data-inbox-batch-snooze-option": "",
			class: h(A(J)(Za, t.classes.action)),
			onClick: (t) => x(e.until)
		}, [c(O(e.label) + " ", 1), o("span", { class: h(Ua) }, O(A(Ft)(e.until, t.now, t.locale)), 3)], 10, Wc))), 128))], 10, Uc)) : i("", !0)], 64));
	}
}), Kc = {
	"data-inbox": "",
	class: "inline-flex"
}, qc = [
	"popovertarget",
	"aria-expanded",
	"aria-controls",
	"aria-label",
	"data-paused"
], Jc = ["id", "aria-labelledby"], Yc = [
	"id",
	"role",
	"aria-labelledby",
	"aria-busy"
], Xc = { class: "sr-only" }, Zc = { role: "alert" }, Qc = ["data-inbox-selecting"], $c = { role: "alert" }, el = /* @__PURE__ */ u({
	__name: "NotificationCenter",
	props: /*@__PURE__*/ f({
		labels: { default: () => ({}) },
		badge: { default: "count" },
		count: { default: "unseen" },
		maxCount: { default: 99 },
		href: { default: void 0 },
		icons: { default: () => ({}) },
		iconResolver: {
			type: [Function, null],
			default: void 0
		},
		classes: { default: () => ({}) },
		locale: { default: void 0 },
		group: {
			type: Boolean,
			default: !0
		},
		snooze: {
			type: Function,
			default: void 0
		},
		placement: { default: "bottom-end" }
	}, {
		open: {
			type: Boolean,
			default: !1
		},
		openModifiers: {}
	}),
	emits: /*@__PURE__*/ f(["itemClick", "action"], ["update:open"]),
	setup(t, { emit: u }) {
		let f = t, m = M(t, "open"), _ = u, b = B(), x = j(), E = {
			panel: `${x}-panel`,
			title: `${x}-title`,
			list: `${x}-list`,
			tab: (e) => `${x}-tab-${e}`
		}, k = D(X.getServerSnapshot()), F = C(Date.now()), L = n(() => Xt(f.labels)), z = (e) => Z(L.value[e]), ee = n(() => k.value.counts[f.count]), V = n(() => bs(k.value.filter, L.value)), H = n(() => vs(k.value)), te = D([]), ne = n(() => Ss(k.value.items, te.value)), re = n(() => Cs(k.value, ne.value.length)), ie = n(() => Nt(ne.value, f.group)), U = C(), ae = C(), oe = C(), W = C(), se, ce, le = [], ue, de;
		y(() => {
			rs(), le.push(X.subscribe(() => k.value = X.getSnapshot())), Ht(b.props), k.value = X.getSnapshot(), le.push(Gs(ae.value)), ce = Ps(W.value, (e) => te.value = e, {
				scroller: W.value,
				listed: (e) => X.getSnapshot().items.some((t) => t.id === e)
			}), le.push(() => ce?.destroy());
			let e = Ls(W.value, () => X.getSnapshot().items);
			le.push(() => e.destroy()), se = Vs(U.value, ae.value, {
				onToggle(e) {
					m.value = e, ue?.(), ue = void 0, e ? (de = window.location.href, ue = Gt.subscribe(() => F.value = Gt.getSnapshot()), F.value = Gt.getSnapshot(), X.opened(H.value, {
						markAllAsSeen: !1,
						categories: Object.keys(k.value.categoryFilter)
					})) : X.closed({ markAllAsSeen: !1 });
				},
				onEndReached: () => void X.loadMore(),
				placement: () => f.placement
			}), le.push(R.on("navigate", () => window.location.href !== de && se?.close())), G(m.value);
		});
		let G = (e) => {
			let t = ae.value?.matches(":popover-open") ?? !1;
			e && !t ? ae.value?.showPopover() : !e && t && se?.close();
		};
		N(m, G), N([
			k,
			m,
			oe
		], () => se?.observe(m.value ? oe.value ?? null : null), { flush: "post" }), N(() => f.placement, () => se?.place()), N(() => H.value.join(), () => {
			m.value && H.value.length > 0 && !H.value.includes(k.value.filter) && X.load(H.value[0], k.value.category);
		}), v(() => {
			m.value && X.closed({ markAllAsSeen: !1 }), le.forEach((e) => e()), ue?.(), se?.destroy();
		});
		let K = (e) => Ws(e, ae.value), fe = () => se?.close(), q = n(() => ({
			titleId: E.title,
			title: z("title"),
			tabId: E.tab,
			listId: E.list,
			close: fe
		})), pe = D([]), me = n(() => ne.value.some((e) => pe.value.includes(e.id)));
		N(() => `${k.value.filter}|${k.value.category}|${m.value}|${k.value.selectable}`, () => {
			pe.value = [], ce?.release();
		});
		let he = (e, t) => {
			pe.value = Ns(pe.value, e, t);
		}, ge = (e) => {
			let t = Rs(e, k.value.items);
			t?.action ? _("action", t.item, t.action, e) : t && _("itemClick", t.item, e);
		};
		return (t, n) => (S(), a("div", Kc, [o("button", {
			ref_key: "trigger",
			ref: U,
			type: "button",
			popovertarget: E.panel,
			"aria-haspopup": "dialog",
			"aria-expanded": m.value ? "true" : "false",
			"aria-controls": E.panel,
			"aria-label": A(Ks)(L.value, ee.value, f.maxCount, f.locale, k.value.pausedUntil !== null),
			"data-inbox-bell": "",
			"data-paused": k.value.pausedUntil === null ? void 0 : "true",
			class: h(A(J)(Ji, f.classes.bell))
		}, [T(t.$slots, "trigger", {
			open: m.value,
			count: ee.value,
			counts: k.value.counts
		}, () => [l($, {
			name: k.value.pausedUntil === null ? "bell" : "paused",
			context: {
				component: "NotificationCenter",
				part: "bell"
			},
			icons: f.icons,
			resolver: f.iconResolver,
			class: "size-5"
		}, null, 8, [
			"name",
			"icons",
			"resolver"
		]), f.badge !== "none" && ee.value > 0 ? T(t.$slots, "badge", {
			count: ee.value,
			text: A(qt)(ee.value, f.maxCount, f.locale)
		}, () => [f.badge === "count" ? (S(), a("span", {
			key: 0,
			"data-inbox-badge": "",
			"aria-hidden": "true",
			class: h(A(J)(Yi, f.classes.badge))
		}, O(A(qt)(ee.value, f.maxCount, f.locale)), 3)) : (S(), a("span", {
			key: 1,
			"data-inbox-badge": "",
			"aria-hidden": "true",
			class: h(A(J)(Xi, f.classes.badge))
		}, null, 2))], void 0, 0) : i("", !0)])], 10, qc), o("div", {
			id: E.panel,
			ref_key: "panel",
			ref: ae,
			popover: "auto",
			role: "dialog",
			"aria-labelledby": E.title,
			tabindex: "-1",
			"data-inbox-panel": "",
			class: h(A(J)(Zi, f.classes.panel)),
			onKeydown: K,
			onClickCapture: ge
		}, [o("div", { class: h(Qi) }, [
			l(mc, {
				component: "NotificationCenter",
				state: k.value,
				filter: k.value.filter,
				category: k.value.category,
				items: k.value.items,
				labels: L.value,
				icons: f.icons,
				"icon-resolver": f.iconResolver,
				classes: f.classes,
				locale: f.locale,
				"max-count": f.maxCount,
				now: F.value,
				panel: q.value,
				open: m.value
			}, s({ _: 2 }, [t.$slots.header ? {
				name: "header",
				fn: P((e) => [T(t.$slots, "header", g(d(e)))]),
				key: "0"
			} : void 0, t.$slots.tab ? {
				name: "tab",
				fn: P((e) => [T(t.$slots, "tab", g(d(e)))]),
				key: "1"
			} : void 0]), 1032, [
				"state",
				"filter",
				"category",
				"items",
				"labels",
				"icons",
				"icon-resolver",
				"classes",
				"locale",
				"max-count",
				"now",
				"panel",
				"open"
			]),
			o("div", {
				id: E.list,
				ref_key: "scroller",
				ref: W,
				"data-inbox-scroller": "",
				role: H.value.length > 1 ? "tabpanel" : void 0,
				"aria-labelledby": H.value.length > 1 ? E.tab(k.value.filter) : void 0,
				"aria-busy": k.value.status === "loading" || k.value.loadingMore || void 0,
				class: h(Ta)
			}, [o("div", {
				"aria-live": "polite",
				class: h(Ea)
			}, [te.value.length > 0 ? (S(), a("button", {
				key: 0,
				type: "button",
				"data-inbox-show-new": "",
				class: h(Da),
				onClick: n[0] ||= (e) => A(ce)?.reveal()
			}, O(A(Z)(L.value.showNew, { count: te.value.length })), 3)) : i("", !0)], 2), re.value === "loading" ? (S(), a("div", {
				key: 0,
				role: "status",
				class: h(so)
			}, [T(t.$slots, "loading", {}, () => [l($, {
				name: "spinner",
				context: {
					component: "NotificationCenter",
					part: "loading"
				},
				icons: f.icons,
				resolver: f.iconResolver,
				class: h([co, "motion-safe:animate-spin"])
			}, null, 8, [
				"icons",
				"resolver",
				"class"
			]), o("span", Xc, O(z("loading")), 1)])], 2)) : re.value === "error" ? (S(), a("div", {
				key: 1,
				"data-inbox-error": "",
				class: h(so)
			}, [T(t.$slots, "error", {
				more: !1,
				retry: () => void A(X).load()
			}, () => [o("p", Zc, O(z("error")), 1), o("button", {
				type: "button",
				"data-inbox-retry": "",
				class: h(Za),
				onClick: n[1] ||= (e) => A(X).load()
			}, O(z("retry")), 3)])], 2)) : re.value === "empty" ? (S(), a("div", {
				key: 2,
				"data-inbox-empty": "",
				class: h(so)
			}, [T(t.$slots, "empty", { filter: k.value.filter }, () => [l($, {
				name: "empty",
				context: {
					component: "NotificationCenter",
					part: "empty",
					filter: k.value.filter
				},
				icons: f.icons,
				resolver: f.iconResolver,
				class: h(co)
			}, null, 8, [
				"context",
				"icons",
				"resolver",
				"class"
			]), o("p", null, O(V.value), 1)])], 2)) : (S(), a(e, { key: 3 }, [o("ul", {
				role: "list",
				"data-inbox-selecting": me.value || void 0,
				class: h(A(J)(Oa, f.classes.list))
			}, [(S(!0), a(e, null, w(ie.value, (e) => (S(), r(Lc, {
				key: e.key,
				group: e,
				now: F.value,
				labels: L.value,
				icons: f.icons,
				"icon-resolver": f.iconResolver,
				classes: f.classes,
				locale: f.locale,
				"pending-actions": k.value.pendingActions,
				snooze: f.snooze,
				"allowed-actions": k.value.allowedActions,
				selected: k.value.selectable ? pe.value : void 0,
				select: k.value.selectable ? he : void 0
			}, s({ _: 2 }, [t.$slots.item ? {
				name: "item",
				fn: P((e) => [T(t.$slots, "item", p({ ref_for: !0 }, e))]),
				key: "0"
			} : void 0]), 1032, [
				"group",
				"now",
				"labels",
				"icons",
				"icon-resolver",
				"classes",
				"locale",
				"pending-actions",
				"snooze",
				"allowed-actions",
				"selected",
				"select"
			]))), 128))], 10, Qc), k.value.hasMore && k.value.moreFailed ? (S(), a("div", {
				key: 0,
				"data-inbox-more-failed": "",
				class: h(so)
			}, [T(t.$slots, "error", {
				more: !0,
				retry: () => void A(X).loadMore({ retry: !0 })
			}, () => [o("p", $c, O(z("error")), 1), o("button", {
				type: "button",
				"data-inbox-retry": "",
				class: h(Za),
				onClick: n[2] ||= (e) => A(X).loadMore({ retry: !0 })
			}, O(z("retry")), 3)])], 2)) : k.value.hasMore ? (S(), a("div", {
				key: 1,
				ref_key: "sentinel",
				ref: oe,
				"aria-hidden": "true",
				class: h(lo)
			}, [k.value.loadingMore ? (S(), r($, {
				key: 0,
				name: "spinner",
				context: {
					component: "NotificationCenter",
					part: "loading-more"
				},
				icons: f.icons,
				resolver: f.iconResolver,
				class: h(Fi)
			}, null, 8, [
				"icons",
				"resolver",
				"class"
			])) : i("", !0)], 2)) : i("", !0)], 64))], 10, Yc),
			l(Gc, {
				selected: pe.value,
				"onUpdate:selected": n[3] ||= (e) => pe.value = e,
				component: "NotificationCenter",
				items: ne.value,
				filter: k.value.filter,
				"allowed-actions": k.value.allowedActions,
				now: F.value,
				labels: L.value,
				icons: f.icons,
				"icon-resolver": f.iconResolver,
				classes: f.classes,
				locale: f.locale,
				snooze: f.snooze
			}, null, 8, [
				"selected",
				"items",
				"filter",
				"allowed-actions",
				"now",
				"labels",
				"icons",
				"icon-resolver",
				"classes",
				"locale",
				"snooze"
			]),
			t.$slots.footer || f.href ? T(t.$slots, "footer", {
				href: f.href,
				close: fe
			}, () => [l(A(I), {
				href: f.href,
				"data-inbox-view-all": "",
				class: h(Zo)
			}, {
				default: P(() => [c(O(z("viewAll")), 1)]),
				_: 1
			}, 8, ["href", "class"])], void 0, 0) : i("", !0)
		], 2)], 42, Jc)]));
	}
}), tl = { class: "sr-only" }, nl = ["aria-busy", "onClick"], rl = /* @__PURE__ */ u({
	__name: "NotificationList",
	props: {
		data: {},
		filter: { default: void 0 },
		labels: { default: () => ({}) },
		icons: { default: () => ({}) },
		iconResolver: {
			type: [Function, null],
			default: void 0
		},
		classes: { default: () => ({}) },
		locale: { default: void 0 },
		buffer: { default: 250 },
		manual: {
			type: Boolean,
			default: !1
		},
		preserveUrl: {
			type: Boolean,
			default: !1
		},
		category: { default: void 0 },
		group: {
			type: Boolean,
			default: !0
		},
		snooze: {
			type: Function,
			default: void 0
		},
		maxCount: { default: 99 }
	},
	emits: ["itemClick", "action"],
	setup(t, { emit: c }) {
		let u = t, f = c, m = B(), _ = D(X.getServerSnapshot()), b = C(Date.now()), x = n(() => Xt(u.labels)), E = n(() => Os(m.url, _.value, u.filter, u.category)), k = n(() => bs(E.value.filter, x.value)), j = C(), M = n(() => {
			let e = m.props[u.data];
			return Array.isArray(e?.data) ? e.data.map(ht).filter((e) => e !== void 0) : [];
		}), I = () => Mt(X, M.value, E.value.filter, E.value.category), L = D([]), R = n(() => (_.value, Ss(I(), L.value))), z = n(() => Nt(R.value, u.group)), ee = n(() => !!m.scrollProps?.[u.data]?.nextPage), V = (e, t) => Ds(m.url, e, t, m.scrollProps?.[u.data]?.pageName), H = D([]), te = n(() => R.value.some((e) => H.value.includes(e.id))), ne = (e, t) => {
			H.value = Ns(H.value, e, t);
		}, re, ie = [];
		N(() => `${E.value.filter}|${E.value.category}|${_.value.selectable}`, () => {
			H.value = [], re?.release();
		});
		let U = (e) => {
			let t = Rs(e, R.value);
			t?.action ? f("action", t.item, t.action, e) : t && f("itemClick", t.item, e);
		};
		return y(() => {
			rs(), ie.push(X.subscribe(() => _.value = X.getSnapshot())), ie.push(Gt.subscribe(() => b.value = Gt.getSnapshot())), Ht(m.props), X.remember(M.value), ie.push(N(M, (e) => X.remember(e))), _.value = X.getSnapshot(), b.value = Gt.getSnapshot(), ie.push(Gs(j.value)), re = Ps(j.value, (e) => L.value = e, { listed: (e) => I().some((t) => t.id === e) }), ie.push(() => re?.destroy());
			let e = Ls(j.value, () => R.value, null);
			ie.push(() => e.destroy());
		}), v(() => ie.forEach((e) => e())), (t, n) => (S(), a("div", {
			ref_key: "root",
			ref: j,
			"data-inbox-list": "",
			tabindex: "-1",
			onKeydown: n[2] ||= (e) => A(Ws)(e, j.value),
			onClickCapture: U
		}, [
			l(mc, {
				component: "NotificationList",
				state: _.value,
				filter: E.value.filter,
				category: E.value.category,
				items: R.value,
				labels: x.value,
				icons: u.icons,
				"icon-resolver": u.iconResolver,
				classes: u.classes,
				locale: u.locale,
				"max-count": u.maxCount,
				now: b.value,
				href: V
			}, s({ _: 2 }, [t.$slots.header ? {
				name: "header",
				fn: P((e) => [T(t.$slots, "header", g(d(e)))]),
				key: "0"
			} : void 0, t.$slots.tab ? {
				name: "tab",
				fn: P((e) => [T(t.$slots, "tab", g(d(e)))]),
				key: "1"
			} : void 0]), 1032, [
				"state",
				"filter",
				"category",
				"items",
				"labels",
				"icons",
				"icon-resolver",
				"classes",
				"locale",
				"max-count",
				"now"
			]),
			o("div", {
				"aria-live": "polite",
				class: h(Ea)
			}, [L.value.length > 0 ? (S(), a("button", {
				key: 0,
				type: "button",
				"data-inbox-show-new": "",
				class: h(Da),
				onClick: n[0] ||= (e) => A(re)?.reveal()
			}, O(A(Z)(x.value.showNew, { count: L.value.length })), 3)) : i("", !0)], 2),
			l(A(F), {
				data: u.data,
				buffer: u.buffer,
				manual: u.manual,
				"preserve-url": u.preserveUrl,
				as: "ul",
				role: "list",
				hidden: R.value.length === 0 || void 0,
				"data-inbox-selecting": te.value || void 0,
				class: h(A(J)(Oa, u.classes.list))
			}, s({
				loading: P(() => [o("div", {
					role: "status",
					class: h(lo)
				}, [l($, {
					name: "spinner",
					context: {
						component: "NotificationList",
						part: "loading-more"
					},
					icons: u.icons,
					resolver: u.iconResolver,
					class: h(Fi)
				}, null, 8, [
					"icons",
					"resolver",
					"class"
				]), o("span", tl, O(A(Z)(x.value.loading)), 1)], 2)]),
				default: P(() => [(S(!0), a(e, null, w(z.value, (e) => (S(), r(Lc, {
					key: e.key,
					group: e,
					now: b.value,
					labels: x.value,
					icons: u.icons,
					"icon-resolver": u.iconResolver,
					classes: u.classes,
					locale: u.locale,
					"pending-actions": _.value.pendingActions,
					snooze: u.snooze,
					"allowed-actions": _.value.allowedActions,
					selected: _.value.selectable ? H.value : void 0,
					select: _.value.selectable ? ne : void 0
				}, s({ _: 2 }, [t.$slots.item ? {
					name: "item",
					fn: P((e) => [T(t.$slots, "item", p({ ref_for: !0 }, e))]),
					key: "0"
				} : void 0]), 1032, [
					"group",
					"now",
					"labels",
					"icons",
					"icon-resolver",
					"classes",
					"locale",
					"pending-actions",
					"snooze",
					"allowed-actions",
					"selected",
					"select"
				]))), 128))]),
				_: 2
			}, [u.manual ? {
				name: "next",
				fn: P(({ fetch: e, hasMore: t, loading: n }) => [t ? (S(), a("div", {
					key: 0,
					class: h(lo)
				}, [o("button", {
					type: "button",
					"data-inbox-load-more": "",
					"aria-busy": n || void 0,
					class: h(Za),
					onClick: e
				}, O(A(Z)(x.value.loadMore)), 11, nl)], 2)) : i("", !0)]),
				key: "0"
			} : void 0]), 1032, [
				"data",
				"buffer",
				"manual",
				"preserve-url",
				"hidden",
				"data-inbox-selecting",
				"class"
			]),
			R.value.length === 0 && !ee.value ? (S(), a("div", {
				key: 0,
				"data-inbox-empty": "",
				class: h(so)
			}, [T(t.$slots, "empty", { filter: E.value.filter }, () => [l($, {
				name: "empty",
				context: {
					component: "NotificationList",
					part: "empty",
					filter: E.value.filter
				},
				icons: u.icons,
				resolver: u.iconResolver,
				class: h(co)
			}, null, 8, [
				"context",
				"icons",
				"resolver",
				"class"
			]), o("p", null, O(k.value), 1)])], 2)) : i("", !0),
			te.value ? (S(), a("div", {
				key: 1,
				class: h(no)
			}, [l(Gc, {
				selected: H.value,
				"onUpdate:selected": n[1] ||= (e) => H.value = e,
				component: "NotificationList",
				items: R.value,
				filter: E.value.filter,
				"allowed-actions": _.value.allowedActions,
				now: b.value,
				labels: x.value,
				icons: u.icons,
				"icon-resolver": u.iconResolver,
				classes: u.classes,
				locale: u.locale,
				snooze: u.snooze
			}, null, 8, [
				"selected",
				"items",
				"filter",
				"allowed-actions",
				"now",
				"labels",
				"icons",
				"icon-resolver",
				"classes",
				"locale",
				"snooze"
			])], 2)) : i("", !0)
		], 544));
	}
});
// src/usePreferences.ts
function il() {
	let e = B(), t = D(yn), r, i = () => er.load(X.getSnapshot().url);
	y(() => {
		rs(), r = er.subscribe(() => t.value = er.getSnapshot()), Ht(e.props), t.value = er.getSnapshot(), i();
	}), v(() => r?.());
	let a = (e) => n(() => t.value[e]);
	return {
		status: a("status"),
		channels: a("channels"),
		groups: a("groups"),
		categories: a("categories"),
		notificationHours: a("notificationHours"),
		frequencies: a("frequencies"),
		sections: n(() => Dn(t.value)),
		load: i,
		set: er.set,
		setChannel: er.setChannel,
		setFrequency: er.setFrequency,
		setNotificationHours: er.setNotificationHours,
		receives: (e, n) => An(e, n, t.value.channels),
		frequencyApplies: Mn,
		isDisabled: (e, n) => jn(e, n, t.value.channels)
	};
}
// src/usePush.ts
function al() {
	let e = B(), t = D(rr), r;
	y(() => {
		rs(), r = yr.subscribe(() => t.value = yr.getSnapshot()), Ht(e.props), t.value = yr.getSnapshot();
	}), v(() => r?.());
	let i = (e) => n(() => t.value[e]);
	return {
		available: i("available"),
		supported: i("supported"),
		permission: i("permission"),
		subscribed: i("subscribed"),
		busy: i("busy"),
		reason: i("reason"),
		request: i("request"),
		devices: i("devices"),
		deviceState: n(() => ir(t.value)),
		subscribe: yr.enable,
		unsubscribe: yr.disable,
		loadDevices: yr.loadDevices,
		removeDevice: yr.removeDevice
	};
}
// src/NotificationPreferences.vue?vue&type=script&setup=true&lang.ts
var ol = { class: "sr-only" }, sl = { class: "sr-only" }, cl = {
	key: 0,
	"data-inbox-preferences-global": ""
}, ll = [
	"aria-checked",
	"aria-label",
	"data-inbox-preference-channel",
	"onClick"
], ul = { key: 0 }, dl = ["data-inbox-preference-group"], fl = ["colspan"], pl = ["data-inbox-preference-category"], ml = [
	"aria-checked",
	"aria-disabled",
	"aria-label",
	"data-inbox-preference",
	"onClick"
], hl = [
	"value",
	"disabled",
	"aria-label",
	"data-inbox-preference-frequency",
	"onChange"
], gl = ["value"], _l = ["data-state", "aria-busy"], vl = {
	"aria-live": "polite",
	"data-inbox-push-device-status": ""
}, yl = ["aria-disabled"], bl = ["id"], xl = ["aria-labelledby"], Sl = ["aria-label", "onClick"], Cl = ["aria-checked", "aria-label"], wl = ["aria-label", "data-inbox-notification-hours-day"], Tl = [
	"aria-checked",
	"aria-disabled",
	"aria-label",
	"onClick"
], El = { class: "sr-only" }, Dl = [
	"value",
	"disabled",
	"onChange"
], Ol = { class: "sr-only" }, kl = [
	"value",
	"disabled",
	"onChange"
], Al = [
	"disabled",
	"aria-label",
	"onClick"
], jl = [
	"disabled",
	"aria-label",
	"onClick"
], Ml = /* @__PURE__ */ u({
	__name: "NotificationPreferences",
	props: {
		labels: { default: () => ({}) },
		classes: { default: () => ({}) },
		locale: { default: void 0 }
	},
	setup(t) {
		let s = t, { status: u, channels: d, categories: f, sections: p, notificationHours: m, frequencies: g, load: _, setChannel: b, setFrequency: x, setNotificationHours: C, receives: E, frequencyApplies: k, isDisabled: M } = il(), P = al(), F = n(() => $n(s.labels)), I = n(() => tr(d.value, f.value, g.value, F.value)), L = (e) => Z(F.value[e]), R = n(() => d.value.some((e) => e.push) ? ar({
			available: P.available.value,
			supported: P.supported.value,
			permission: P.permission.value,
			subscribed: P.subscribed.value,
			busy: P.busy.value,
			reason: P.reason.value,
			request: P.request.value
		}) : null), z = D(0), B = n(() => br(P.devices.value, F.value, z.value, s.locale)), ee = j(), V;
		y(() => {
			V = Gt.subscribe(() => z.value = Gt.getSnapshot()), z.value = Gt.getSnapshot();
		}), v(() => V?.()), N(() => R.value !== null, (e) => {
			e && P.loadDevices();
		}, { immediate: !0 });
		let H = (e, t) => {
			x(e.key, t.target.value);
		}, te = D(null), ne = n(() => Hn(m.value, te.value, s.locale)), re = (e) => {
			e.currentTarget.contains(e.relatedTarget) || (te.value = null);
		}, ie = (e) => {
			let t = Un(m.value, te.value, e);
			t && (te.value = t.editing(te.value), C({ days: { [e.day]: t.ranges } }));
		}, U = (e, t, n, r) => ie({
			kind: "time",
			day: e,
			index: t,
			field: n,
			time: r.target.value
		});
		return (t, n) => (S(), a("div", {
			"data-inbox-preferences": "",
			class: h(uo)
		}, [
			A(u) === "error" ? (S(), a("div", {
				key: 0,
				"data-inbox-preferences-error": "",
				class: h(so)
			}, [o("p", null, O(L("error")), 1), o("button", {
				type: "button",
				class: h(Za),
				onClick: n[0] ||= (...e) => A(_) && A(_)(...e)
			}, O(L("retry")), 3)], 2)) : A(u) !== "ready" && A(f).length === 0 ? (S(), a("div", {
				key: 1,
				role: "status",
				class: h(so)
			}, [l($, {
				name: "spinner",
				context: {
					component: "NotificationPreferences",
					part: "loading"
				},
				class: h(Fi)
			}, null, 8, ["class"]), o("span", ol, O(L("loading")), 1)], 2)) : A(f).length === 0 && !I.value.hasGlobalSwitches && A(m) === null && R.value === null ? (S(), a("div", {
				key: 2,
				"data-inbox-preferences-empty": "",
				class: h(so)
			}, [T(t.$slots, "empty", {}, () => [o("p", null, O(L("empty")), 1)])], 2)) : A(f).length > 0 || I.value.hasGlobalSwitches ? (S(), a("div", {
				key: 3,
				class: h(fo)
			}, [o("table", { class: h(A(J)(po, s.classes.table)) }, [
				o("caption", sl, O(L("title")), 1),
				o("thead", null, [o("tr", null, [
					o("th", {
						scope: "col",
						class: h(A(J)(mo, s.classes.head))
					}, O(L("category")), 3),
					(S(!0), a(e, null, w(A(d), (e) => (S(), a("th", {
						key: e.key,
						scope: "col",
						class: h(A(J)(ho, s.classes.head))
					}, [T(t.$slots, "channel", { channel: e }, () => [c(O(e.label), 1)])], 2))), 128)),
					I.value.hasFrequencies ? (S(), a("th", {
						key: 0,
						scope: "col",
						class: h(A(J)(To, s.classes.head))
					}, O(L("frequency")), 3)) : i("", !0)
				])]),
				I.value.hasGlobalSwitches ? (S(), a("tbody", cl, [o("tr", { class: h(A(J)(go, s.classes.row)) }, [
					o("th", {
						scope: "row",
						class: h(yo)
					}, [o("span", { class: h(A(J)(bo, s.classes.label)) }, O(L("global")), 3), o("span", { class: h(A(J)(Co, s.classes.description)) }, O(L("globalDescription")), 3)], 2),
					(S(!0), a(e, null, w(A(d), (e) => (S(), a("td", {
						key: e.key,
						class: h(wo)
					}, [e.globalSwitch ? (S(), a("button", {
						key: 0,
						type: "button",
						role: "switch",
						"aria-checked": e.enabled ? "true" : "false",
						"aria-label": A(Z)(F.value.toggle, {
							category: L("global"),
							channel: e.label
						}),
						"data-inbox-preference-channel": e.key,
						class: h(A(J)(Yo, s.classes.switch)),
						onClick: (t) => A(b)(e.key, !e.enabled)
					}, [o("span", {
						"aria-hidden": "true",
						class: h(Xo)
					}, null, 2)], 10, ll)) : i("", !0)], 2))), 128)),
					I.value.hasFrequencies ? (S(), a("td", ul)) : i("", !0)
				], 2)])) : i("", !0),
				(S(!0), a(e, null, w(A(p), (n) => (S(), a("tbody", {
					key: n.group?.key ?? "",
					"data-inbox-preference-group": n.group?.key
				}, [n.group ? (S(), a("tr", {
					key: 0,
					class: h(go)
				}, [o("th", {
					scope: "rowgroup",
					colspan: I.value.columns,
					class: h(A(J)(_o, s.classes.group))
				}, [T(t.$slots, "group", { group: n.group }, () => [o("span", { class: h(vo) }, O(n.group.label), 3), n.group.description ? (S(), a("span", {
					key: 0,
					class: h(A(J)(Co, s.classes.description))
				}, O(n.group.description), 3)) : i("", !0)])], 10, fl)], 2)) : i("", !0), (S(!0), a(e, null, w(n.categories, (n) => (S(), a("tr", {
					key: n.key,
					"data-inbox-preference-category": n.key,
					class: h(A(J)(go, s.classes.row))
				}, [
					o("th", {
						scope: "row",
						class: h(yo)
					}, [T(t.$slots, "category", { category: n }, () => [
						o("span", { class: h(A(J)(xo, s.classes.label)) }, O(n.label), 3),
						n.locked ? (S(), a("span", {
							key: 0,
							class: h(A(J)(So, s.classes.badge))
						}, O(L("locked")), 3)) : i("", !0),
						n.description ? (S(), a("span", {
							key: 1,
							class: h(A(J)(Co, s.classes.description))
						}, O(n.description), 3)) : i("", !0)
					])], 2),
					(S(!0), a(e, null, w(A(d), (e) => (S(), a("td", {
						key: e.key,
						class: h(wo)
					}, [n.channels[e.key] === void 0 ? i("", !0) : (S(), a("button", {
						key: 0,
						type: "button",
						role: "switch",
						"aria-checked": A(E)(n, e) ? "true" : "false",
						"aria-disabled": A(M)(n, e) || void 0,
						"aria-label": A(Z)(F.value.toggle, {
							category: n.label,
							channel: e.label
						}),
						"data-inbox-preference": `${n.key}.${e.key}`,
						class: h(A(J)(Yo, s.classes.switch)),
						onClick: (t) => A(nr)(n, e, A(d))
					}, [o("span", {
						"aria-hidden": "true",
						class: h(Xo)
					}, null, 2)], 10, ml))], 2))), 128)),
					I.value.hasFrequencies ? (S(), a("td", {
						key: 0,
						class: h(Eo)
					}, [n.frequency === null ? i("", !0) : (S(), a("select", {
						key: 0,
						value: n.frequency,
						disabled: !A(k)(n, A(d)),
						"aria-label": A(Z)(F.value.frequencyLabel, { category: n.label }),
						"data-inbox-preference-frequency": n.key,
						class: h(A(J)(Jo, s.classes.select)),
						onChange: (e) => H(n, e)
					}, [(S(!0), a(e, null, w(I.value.frequencyOptions, (e) => (S(), a("option", {
						key: e.value,
						value: e.value
					}, O(e.label), 9, gl))), 128))], 42, hl))], 2)) : i("", !0)
				], 10, pl))), 128))], 8, dl))), 128))
			], 2)], 2)) : i("", !0),
			R.value !== null && A(u) !== "error" ? (S(), a("div", {
				key: 4,
				"data-inbox-push-device": "",
				"data-state": R.value.state,
				"aria-busy": R.value.state === "busy" ? "true" : void 0,
				class: h(Do)
			}, [o("div", { class: h(ko) }, [o("div", { class: h(Ao) }, [o("span", { class: h(A(J)(bo, s.classes.label)) }, O(L("pushDevice")), 3), o("div", vl, [R.value.hint ? (S(), a("p", {
				key: 0,
				class: h(A(J)(jo, s.classes.description))
			}, O(L(R.value.text)), 3)) : (S(), a("span", {
				key: 1,
				class: h(A(J)(Co, s.classes.description))
			}, O(L(R.value.text)), 3))])], 2), R.value.button ? (S(), a("button", {
				key: 0,
				type: "button",
				"aria-disabled": R.value.state === "busy" || void 0,
				"data-inbox-push-device-button": "",
				class: h(A(J)(R.value.button.primary ? Xa : Za, Mo)),
				onClick: n[1] ||= (e) => A(xr)(R.value)
			}, [R.value.state === "busy" ? (S(), r($, {
				key: 0,
				name: "spinner",
				context: {
					component: "NotificationPreferences",
					part: "push-busy"
				},
				class: h(Ui)
			}, null, 8, ["class"])) : i("", !0), c(" " + O(L(R.value.button.label)), 1)], 10, yl)) : i("", !0)], 2), B.value.length > 0 ? (S(), a("div", {
				key: 0,
				"data-inbox-push-other-devices": "",
				class: h(No)
			}, [o("p", {
				id: A(ee),
				class: h(Po)
			}, O(L("pushDevices")), 11, bl), o("ul", {
				"aria-labelledby": A(ee),
				class: h(Fo)
			}, [(S(!0), a(e, null, w(B.value, (e) => (S(), a("li", {
				key: e.id,
				"data-inbox-push-other-device": "",
				class: h(Io)
			}, [o("div", { class: h(Oo) }, [o("span", { class: h(A(J)(bo, s.classes.label)) }, O(e.name), 3), o("span", { class: h(A(J)(Co, s.classes.description)) }, O(e.active), 3)], 2), o("button", {
				type: "button",
				"aria-label": e.removeLabel,
				"data-inbox-push-other-device-remove": "",
				class: h(A(J)(Za, Mo)),
				onClick: (t) => A(P).removeDevice(e.id)
			}, O(L("pushDeviceRemove")), 11, Sl)], 2))), 128))], 10, xl)], 2)) : i("", !0)], 10, _l)) : i("", !0),
			A(m) !== null && A(u) !== "error" ? (S(), a("div", {
				key: 5,
				"data-inbox-preferences-notification-hours": "",
				class: h(Lo)
			}, [o("div", { class: h(Ro) }, [o("button", {
				type: "button",
				role: "switch",
				"aria-checked": A(m).enabled ? "true" : "false",
				"aria-label": L("notificationHours"),
				"data-inbox-notification-hours": "",
				class: h(A(J)(Yo, s.classes.switch)),
				onClick: n[2] ||= (e) => A(C)({ enabled: !A(m).enabled })
			}, [o("span", {
				"aria-hidden": "true",
				class: h(Xo)
			}, null, 2)], 10, Cl), o("div", null, [o("span", { class: h(A(J)(bo, s.classes.label)) }, O(L("notificationHours")), 3), o("span", { class: h(A(J)(Co, s.classes.description)) }, O(L("notificationHoursDescription")), 3)])], 2), o("div", { class: h(zo) }, [(S(!0), a(e, null, w(ne.value, (t) => (S(), a("div", {
				key: t.day,
				role: "group",
				"aria-label": t.name,
				"data-inbox-notification-hours-day": t.day,
				class: h(Bo),
				onFocusout: re
			}, [o("div", { class: h(Vo) }, [o("button", {
				type: "button",
				role: "switch",
				"aria-checked": t.ranges.length > 0 ? "true" : "false",
				"aria-disabled": t.locked || void 0,
				"aria-label": A(Z)(F.value.notificationHoursDay, { day: t.name }),
				"data-inbox-notification-hours-day-switch": "",
				class: h(A(J)(Yo, s.classes.switch)),
				onClick: (e) => ie({
					kind: "toggle",
					day: t.day
				})
			}, [o("span", {
				"aria-hidden": "true",
				class: h(Xo)
			}, null, 2)], 10, Tl), o("span", null, O(t.name), 1)], 2), t.ranges.length > 0 ? (S(), a("div", {
				key: 0,
				class: h(Ho)
			}, [(S(!0), a(e, null, w(t.ranges, ([e, n], r) => (S(), a("div", {
				key: r,
				class: h(Uo)
			}, [
				o("label", { class: h(Ko) }, [o("span", El, O(L("notificationHoursStart")), 1), o("input", {
					type: "time",
					required: "",
					value: e,
					disabled: !A(m).enabled,
					"data-inbox-notification-hours-start": "",
					class: h(A(J)(qo, s.classes.time)),
					onChange: (e) => U(t.day, r, "start", e)
				}, null, 42, Dl)], 2),
				o("span", {
					"aria-hidden": "true",
					class: h(Ko)
				}, "–", 2),
				o("label", { class: h(Ko) }, [o("span", Ol, O(L("notificationHoursEnd")), 1), o("input", {
					type: "time",
					required: "",
					value: n,
					disabled: !A(m).enabled,
					"data-inbox-notification-hours-end": "",
					class: h(A(J)(qo, s.classes.time)),
					onChange: (e) => U(t.day, r, "end", e)
				}, null, 42, kl)], 2),
				t.ranges.length > 1 ? (S(), a("button", {
					key: 0,
					type: "button",
					disabled: !A(m).enabled,
					"aria-label": A(Z)(F.value.notificationHoursRemoveLabel, {
						start: e,
						end: n,
						day: t.name
					}),
					"data-inbox-notification-hours-remove": "",
					class: h(Go),
					onClick: (e) => ie({
						kind: "remove",
						day: t.day,
						index: r
					})
				}, O(L("notificationHoursRemove")), 11, Al)) : i("", !0),
				r === t.ranges.length - 1 ? (S(), a("button", {
					key: 1,
					type: "button",
					disabled: !t.canAdd,
					"aria-label": A(Z)(F.value.notificationHoursAddLabel, { day: t.name }),
					"data-inbox-notification-hours-add": "",
					class: h(Go),
					onClick: (e) => ie({
						kind: "add",
						day: t.day
					})
				}, O(L("notificationHoursAdd")), 11, jl)) : i("", !0)
			], 2))), 128))], 2)) : (S(), a("p", {
				key: 1,
				class: h(Wo)
			}, O(L("notificationHoursOff")), 3))], 42, wl))), 128))], 2)], 2)) : i("", !0)
		], 2));
	}
});
// src/useNotifications.ts
function Nl() {
	let e = B(), t = D(X.getServerSnapshot()), r;
	y(() => {
		rs(), r = X.subscribe(() => t.value = X.getSnapshot()), Ht(e.props), t.value = X.getSnapshot();
	}), v(() => r?.());
	let i = (e) => n(() => t.value[e]);
	return {
		url: i("url"),
		user: i("user"),
		channel: i("channel"),
		announcementsChannel: i("announcementsChannel"),
		allowedActions: i("allowedActions"),
		selectable: i("selectable"),
		categoryFilter: i("categoryFilter"),
		tabs: i("tabs"),
		counts: i("counts"),
		items: i("items"),
		arrived: i("arrived"),
		filter: i("filter"),
		category: i("category"),
		categoryCounts: i("categoryCounts"),
		status: i("status"),
		loadingMore: i("loadingMore"),
		moreFailed: i("moreFailed"),
		hasMore: i("hasMore"),
		pendingActions: i("pendingActions"),
		pausedUntil: i("pausedUntil"),
		canPause: i("canPause"),
		pausePresets: i("pausePresets"),
		...Vt,
		toast: mi
	};
}
// src/useToasts.ts
var Pl = [];
function Fl(e) {
	let t = B(), r = D(Pl), i = D(jr()), a = Nr(), o, s;
	return y(() => {
		rs(), o = Q.subscribe(() => {
			r.value = Q.getSnapshot(), i.value = jr();
		}), s = N(() => k(e), (e, t, n) => n(Q.attach(e)), { immediate: !0 }), Vr(t.flash), r.value = Q.getSnapshot(), i.value = jr();
	}), v(() => {
		o?.(), s?.(), a.release();
	}), {
		toasts: n(() => r.value.filter((t) => t.toaster === k(e))),
		toast: mi,
		update: Q.update,
		dismiss: Q.dismiss,
		pause: a.pause,
		resume: a.resume,
		timer: (e) => (i.value, Q.timer(e)),
		runAction: (e, t, n) => n ? ci(e, t, n) : si(e, t)
	};
}
// src/iconResolver.ts
var Il = Ve, Ll = He;
export { Kr as DEFAULT_ERROR_MESSAGES, Yt as DEFAULT_INBOX_LABELS, Zn as DEFAULT_PREFERENCES_LABELS, el as NotificationCenter, Mc as NotificationItem, rl as NotificationList, Ml as NotificationPreferences, ms as Toaster, Nt as groupItems, X as inboxStore, rs as initNotifications, ct as isSnoozed, Lt as pauseEnd, zt as pauseTime, er as preferencesStore, Kt as relativeTime, pn as requestNotificationPermission, Ll as resolveIcon, Il as setIconResolver, Ke as setTranslations, Pt as snoozeOptions, mi as toast, Ye as trans, Nl as useNotifications, il as usePreferences, al as usePush, Fl as useToasts };
