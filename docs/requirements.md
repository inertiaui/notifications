---
title: Requirements
description: Check the backend requirements for Laravel PHP, Laravel Rust or Laravel Go and the shared Vue, React and Tailwind CSS versions.
---

# Requirements

Laravel PHP, Laravel Rust and Laravel Go serve the same Inertia responses to the Vue and React components.

| Dependency | Laravel PHP | Laravel Rust | Laravel Go |
| --- | --- | --- | --- |
| Language | PHP 8.3+ | Rust 1.99+ (edition 2024) | Go 1.27+ |
| Framework and adapter | Laravel 12 or 13 and Inertia Laravel 3.8+ | Any 0.7 release of [`laravel-rust`](https://github.com/laravel/rust-framework), and `inertia-laravel-rust` 0.1.1 or later. | [Laravel Go](https://laravel.com/go/docs) 0.5, 0.6 or 0.7, which includes the Inertia adapter. |
| Notification storage | Laravel database connection. The package tests SQLite, MySQL and PostgreSQL. | The application's default Laravel Rust database connection, or the one that `CenterConfig.connection` names. The crate tests SQLite, PostgreSQL, MySQL and MariaDB. | The application's default Laravel Go database connection, or the one that `cfg.Connection` names. The module tests SQLite, PostgreSQL, MySQL and MariaDB. |

## Frontend

| Dependency | Version |
| --- | --- |
| Inertia.js | 3.11+ |
| Vue or React | Vue 3.5+ or React 19 |
| Tailwind CSS | 4.3+ |

Continue with [installation](/installation) or check the [backend differences](/backend-differences) for delivery hooks, background workers and testing.
