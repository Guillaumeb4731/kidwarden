# Contributing to KidWarden

*En français : vous pouvez écrire tickets et pull requests en français.*

Thank you for helping. Issues and pull requests are welcome in English or French.

## Report a bug or suggest a feature

Use the [issue forms](https://github.com/Guillaumeb4731/kidwarden/issues/new/choose).
Results on a distribution we have not tested, such as Debian or Linux Mint, are very
useful, even when everything works.

Do not open a public issue for a security problem: see [SECURITY.md](SECURITY.md).

## Contribute code

1. Read [how to build and try KidWarden](docs/DEVELOPPEMENT.md) (in French). You can run
   the daemon and the app without installing them.
2. For a large change, open an issue first so we can agree on the approach.
3. Create a branch and run the same checks as the CI:

   ```sh
   cargo fmt --all --check
   cargo clippy --locked --all-targets -- -D warnings
   cargo test --locked
   (cd gui/ui && npm ci && npm run build)
   ```

4. Open a pull request against `main`. Both CI jobs must pass.

Code comments and technical documentation are in French.

## Translate

Every text exists in English, French, Spanish and Italian, and the build fails if one is
missing. To fix a translation, edit:

- the app: `gui/ui/src/lib/i18n/`;
- the daemon, the command line and the category names: the `texts!` blocks in the Rust
  code, mostly in `texts.rs` files.

To add a language, see the
[languages section of the architecture document](docs/ARCHITECTURE.md#langues) (in French).

## License

By contributing, you agree that your work is distributed under
[GPL-3.0-or-later](LICENSE).
