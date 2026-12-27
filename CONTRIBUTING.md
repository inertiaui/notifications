# Contributing

Contributions are **welcome** and will be fully **credited**.

Please read and understand the contribution guide before creating an issue or pull request.

## Etiquette

This project is open source, and as such, the maintainers give their free time to build and maintain the source code
held within. They make the code freely available in the hope that it will be of use to other developers. It would be
extremely unfair for them to suffer abuse or anger for their hard work.

Please be considerate towards maintainers when raising issues or presenting pull requests. Let's show the
world that developers are civilized and selfless people.

It's the duty of the maintainer to ensure that all submissions to the project are of sufficient
quality to benefit the project. Many developers have different skillsets, strengths, and weaknesses. Respect the maintainer's decision, and do not be upset or abusive if your submission is not used.

## Viability

Before requesting or submitting a new feature, consider whether it might be useful to others. Open
source projects are used by many developers, who may have entirely different needs to your own. Think about
whether or not your feature is likely to be used by other users of the project.

## Procedure

Before filing an issue:

- Attempt to replicate the problem, to ensure that it wasn't a coincidental incident.
- Check to make sure your feature suggestion isn't already present within the project.
- Check the pull requests tab to ensure that the bug doesn't have a fix in progress.
- Check the pull requests tab to ensure that the feature isn't already in progress.

Before submitting a pull request:

- Check the codebase to ensure that your feature doesn't already exist.
- Check the pull requests to ensure that another person hasn't already submitted the feature or fix.

## Requirements

The repository holds the Laravel PHP package, the Vue and React packages, and the Laravel Rust crate. Run the checks for the parts you change before you open a pull request.

`composer all` runs the PHP checks and tests, the JavaScript lint, format, unit test and type checks, and the check that the Boost guide matches the docs. `composer build` also builds the packages, the demo app and the docs.

The Rust code is in two Cargo workspaces. `rust/` holds the `inertiaui-notifications` crate, with the Laravel adapter in `rust/src/adapter`. `rust/examples/laravel` holds the demo app, which tests the adapter and compiles the docs examples. CI runs these commands in both directories:

```sh
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features
cargo test --locked --all-features --no-fail-fast
cargo audit
```

The crate's tests use an in-memory SQLite database. To run them on PostgreSQL, MySQL or MariaDB, set `TEST_DATABASE_URL`, such as `postgres://postgres@127.0.0.1/notifications_test` or `mariadb://root@127.0.0.1/notifications_test`. Each test borrows a copy of that database, so the user needs permission to create databases.

In `rust/`, `cargo publish --locked --dry-run --features database-sqlite` builds the crate from the files crates.io receives. Laravel Rust's database layer needs a driver to compile, so the check enables one. `rust/src/push/worker.js` is a copy of `resources/push/worker.js`, so a change to one belongs in both.

The example's ignored test serves its frontend build. Run `node rust/examples/laravel/frontend/build.mjs` first, then `cargo test --locked --all-features -- --include-ignored` in `rust/examples/laravel`.

The browser tests in `rust/examples/laravel/browser` run the Vue components against the demo app in Chromium. After building the frontend, run them from the repository root. Playwright starts the demo with a fresh database, and a run fails when the demo logs a warning or an error:

```bash
pnpm exec playwright install chromium
pnpm exec playwright test -c rust/examples/laravel/browser
```

- **Add tests!** - Your patch won't be accepted if it doesn't have tests.

- **Watch a new test fail** - Break the behavior a new test covers, check that the test fails, then restore it. `rust/scripts/mutations.json` and `rust/scripts/laravel-mutations.json` list one-line breaks of the Rust crate's behavior. Run `python3 -I scripts/check-mutations.py scripts/mutations.json` in `rust/`, and `python3 -I ../../scripts/check-mutations.py ../../scripts/laravel-mutations.json -- --all-features` in `rust/examples/laravel`. Each break must be reported as `KILLED`. Add one to the list for behavior you add.

- **Keep the backends in step** - The PHP, JavaScript and Rust tests read the same fixtures in `tests/Fixtures`, so the Vue and React packages receive the same data from both backends. Change a fixture together with both backends.

- **Document every public Rust item** - The `missing_docs` lint requires a doc comment on every public item, and every public type implements `Debug`. Keep secrets, such as VAPID keys, push endpoints and cookies, out of `Debug` output.

- **Keep the guide's examples compiling** - The example crate's tests compile every `rust [Laravel Rust]` example in `docs/`. A line that starts with `# ` compiles with the example but is hidden on the docs site and in the Boost guide, so use it to define values the example needs instead of leaving the example uncompiled.

- **Document any change in behaviour** - Make sure the `README.md` and the pages in `docs/` are kept up-to-date, and run `pnpm docs:guide` after changing the docs.

- **Consider our release cycle** - We try to follow [SemVer v2.0.0](https://semver.org/). Randomly breaking public APIs is not an option. The Rust crate supports every `laravel-rust` 0.7 release, and the Go module every Laravel Go release from 0.5 to 0.7. CI tests the lowest and newest release of each.

- **One pull request per feature** - If you want to do more than one thing, send multiple pull requests.

- **Send coherent history** - Make sure each individual commit in your pull request is meaningful. Please [squash](https://www.git-scm.com/book/en/v2/Git-Tools-Rewriting-History#Changing-Multiple-Commit-Messages) any intermediate commits you made while developing before submitting.

**Happy coding**!
