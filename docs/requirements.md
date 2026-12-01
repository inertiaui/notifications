---
title: Requirements
description: Check the backend requirements for Laravel PHP or Laravel Rust and the shared Vue, React and Tailwind CSS versions.
---

# Requirements

Laravel PHP and Laravel Rust serve the same Inertia responses to the Vue and React components.

| Dependency | Laravel PHP | Laravel Rust |
| --- | --- | --- |
| Language | PHP 8.3+ | Rust 1.99+ (edition 2024) |
| Framework and adapter | Laravel 12 or 13 and Inertia Laravel 3.8+ | [`laravel-rust`](https://github.com/laravel/rust-framework) and `inertia-laravel-rust` from the 0.1 series. Minimum versions are 0.1.2 and 0.1.1 respectively. |
| Notification storage | Laravel database connection. The package tests SQLite, MySQL and PostgreSQL. | SQLite via SQLx. An app with another primary database can supply a separate SQLite pool for notifications. |

## Frontend

| Dependency | Version |
| --- | --- |
| Inertia.js | 3.11+ |
| Vue or React | Vue 3.5+ or React 19 |
| Tailwind CSS | 4.3+ |

Continue with [installation](/installation) or check the [backend differences](/backend-differences) for delivery hooks, background workers and testing.
