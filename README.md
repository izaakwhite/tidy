# tidy

**A CSS reusability checker for pre-commit hooks.**

`tidy` finds styling you have already written somewhere else: duplicated rules,
copy-pasted declaration blocks, repeated class tokens, and inline styles that
should use an existing class or be moved into a stylesheet. It scans
stylesheets (`.css .scss .less .pcss`, `.styl` best-effort) and markup or
components (`.html .htm .jsx .tsx .js .ts .vue .svelte .astro .php .erb .hbs .twig`,
including their `<style>` blocks) and matches them against each other with
normalised, pattern-based comparisons.

It is **not** a linter or formatter. It does not check formatting, naming or
style rules. Teams usually pair it with their own linter and formatter
(stylelint, Prettier, ...) in the same hook.

## Install

Prebuilt binaries are on the [Releases page](https://github.com/izaakwhite/tidy/releases). Each archive comes with a `.sha256` checksum.

| Platform | Archive |
|---|---|
| Windows 10/11 (x64) | `tidy-<version>-x86_64-pc-windows-msvc.zip` |
| macOS, Apple Silicon | `tidy-<version>-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `tidy-<version>-x86_64-apple-darwin.tar.gz` |
| Ubuntu 22.04+ / glibc Linux (x64) | `tidy-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Any x64 Linux (static, e.g. Alpine, containers) | `tidy-<version>-x86_64-unknown-linux-musl.tar.gz` |

### Linux

```sh
V=v0.1.0
T=x86_64-unknown-linux-gnu        # or x86_64-unknown-linux-musl
curl -fsSLO https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.tar.gz
curl -fsSLO https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.tar.gz.sha256
sha256sum -c tidy-$V-$T.tar.gz.sha256
tar xzf tidy-$V-$T.tar.gz
sudo install tidy-$V-$T/tidy /usr/local/bin/
```

> Some distros ship HTML Tidy as `/usr/bin/tidy`. `/usr/local/bin` comes first on the default PATH; check with `which tidy`.

### macOS

```sh
V=v0.1.0
T=aarch64-apple-darwin            # or x86_64-apple-darwin on Intel
curl -fsSLO https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.tar.gz
tar xzf tidy-$V-$T.tar.gz
xattr -d com.apple.quarantine tidy-$V-$T/tidy 2>/dev/null   # binary is unsigned
sudo install tidy-$V-$T/tidy /usr/local/bin/
```

### Windows (PowerShell)

```powershell
$V = "v0.1.0"; $T = "x86_64-pc-windows-msvc"
Invoke-WebRequest "https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.zip" -OutFile tidy.zip
Expand-Archive tidy.zip -DestinationPath "$env:LOCALAPPDATA\tidy" -Force
# add "$env:LOCALAPPDATA\tidy\tidy-$V-$T" to your PATH
```

### Other options

```sh
gh release download v0.1.0 -R izaakwhite/tidy -p '*linux-gnu.tar.gz'   # GitHub CLI
cargo install --git https://github.com/izaakwhite/tidy                  # build from source
cargo install --path .                                                  # from a local checkout
```

## Run

```sh
tidy --dry                    # report only
yarn tidy --dry               # from this repo, via package.json -> cargo run
```

## Usage

```
tidy [OPTIONS] [PATH]...        PATH defaults to "."
```

| Flag | Meaning |
|------|---------|
| `-h, --help` | Help, with subcategories and examples |
| `--dry` | Report only. Without it, `tidy` **writes safe fixes** (except in `--staged` mode) |
| `-m[=SUBS]`, `--move` | "Should move" checks: `inline`, `style-block` |
| `-u[=SUBS]`, `--use` | "Should use" checks: `exact`, `partial` |
| `-d[=SUBS]`, `--duplicate` | Duplicate checks: `classes`, `selectors`, `blocks`, `props`, `partial` |
| `--threshold <0-1>` | Similarity for partial matches (default `0.75`) |
| `--min-decls <N>` | Minimum declarations for duplicate blocks / partial matches (default `2`; partial always needs at least 3 shared) |
| `--exclude <GLOB>` | Skip paths (gitignore syntax, repeatable) |
| `--staged` | Pre-commit mode: only report findings that touch staged files |
| `--fix` | With `--staged`, write safe fixes too (you then re-stage them) |
| `--strict` | Warnings fail the run too |
| `-q, --quiet` | Print nothing when clean |
| `--brief` | Only the summary box, no per-finding tables |
| `--agent` | Plain one-line-per-finding output for LLM / coding agents |
| `--timings` | Break the elapsed time down by phase |
| `--no-color` | No colours (`NO_COLOR` is honoured too) |

A bare category flag runs all its subcategories. With no `-m/-u/-d` at all,
everything runs. Subcategory lists need `=`, so a path can follow a bare flag:

```sh
tidy -d src                  # every duplicate check, on ./src
tidy -d=props,blocks src     # only those two
tidy -u=exact -m --dry       # exact "should use" + all "should move"
```

`.gitignore` is respected, and `node_modules`, `dist`, `build`, `target` and
`.git` are always skipped.

**Exit codes:** `0` clean or warnings only, `1` errors (or any finding with
`--strict`), `2` usage or IO error. A finding that `tidy` fixed no longer counts,
except in `--staged` mode, where the index still holds the old content until you
re-stage.

## What it flags

| Category / sub | Severity | Fixable | What |
|---|---|---|---|
| `duplicate/classes` | error | yes | Same token twice in one `class` / `className` (`"btn btn primary"`). Fix: dedupe, keeping order |
| `duplicate/selectors` | error if the copies are identical, otherwise warning | | Same selector in the same `@media`/`@supports` context defined more than once, across files too. Lists every location and conflicting props |
| `duplicate/blocks` | error for the same selector, warning for different ones | | Rules with identical declaration sets (order-insensitive, at least `--min-decls`). Suggests `.a, .b { ... }` |
| `duplicate/props` | error (same value) / warning (overridden) | | Property set twice in one rule. Known fallbacks are skipped: vendor values (`display: -webkit-box; display: flex`), or a later `var()`, `calc()`, gradient, `clamp()`, `dvh`... |
| `duplicate/partial` | warning | | Two rules sharing at least 3 declarations with similarity at or above `--threshold`. Shows the shared and differing props |
| `use/exact` | error | yes, for `style="..."` | Inline style equal to a single-class rule (`.name { }`, not inside `@media`). Fix: drop `style`, add the class (`className` in JSX). JSX `style={{}}` is report-only |
| `use/partial` | warning | | Inline style contains a whole class plus extras, or is similar above the threshold. Shows what's missing or extra |
| `move/inline` | warning | | Inline style that matches no class |
| `move/style-block` | warning | | `<style>` in `.html/.htm/.php/.erb/.hbs/.twig` (SFC styles in Vue, Svelte and Astro are fine) |

Similarity is `shared declarations / union of property names`, so two 5-property
rules that differ in one value score 4/5 = 0.8. Values are normalised before
comparison: lower-case properties, collapsed whitespace, lower-case hex,
canonical `!important`. JSX objects are converted (`fontSize: 14` becomes
`font-size: 14px`; unitless props stay bare). Any non-literal JSX or template
value makes the style dynamic, and it is skipped. Comments (`/* */`, plus `//` in
SCSS/Less) are ignored, `@keyframes`, `@font-face` and `@import` are skipped, and
SCSS `&` nesting is resolved.

## Example output

```
■ DUPLICATE STYLING (23)
╭───────────────────────┬────────────────────────────────────────────────┬─────────────────────────────────────────────╮
│ Error Type            ┆ Location                                       ┆ Details                                     │
╞═══════════════════════╪════════════════════════════════════════════════╪═════════════════════════════════════════════╡
│ DUPLICATE › classes   ┆ fixtures/bad-site/index.html:19                ┆ card repeated in class="card shadow card"   │
│ error fixable         ┆                                                ┆ → class="card shadow"                       │
├╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┤
│ DUPLICATE › selectors ┆ fixtures/bad-site/src/styles/components.css:24 ┆ .card-title defined 3x across 2 files       │
│ warning               ┆ fixtures/bad-site/src/styles/components.css:29 ┆ conflicting: font-size (20px / 22px / 18px) │
│                       ┆ fixtures/bad-site/src/styles/legacy.css:3      ┆ → merge into one rule                       │
╰───────────────────────┴────────────────────────────────────────────────┴─────────────────────────────────────────────╯

■ SHOULD USE AN EXISTING CLASS (9)
╭────────────────────┬─────────────────────────────────┬─────────────────────────────────────────────────╮
│ SHOULD USE › exact ┆ fixtures/bad-site/index.html:17 ┆ style="text-align:center; color:#333"           │
│ error fixable      ┆                                 ┆ identical to .center-text (…/global.css:14)     │
│                    ┆                                 ┆ → use .center-text                              │
╰────────────────────┴─────────────────────────────────┴─────────────────────────────────────────────────╯
╭──────────────────────────────────────────────────────────────────────╮
│ tidy summary                                                         │
│ DUPLICATE   classes 8 · selectors 5 · blocks 3 · props 5 · partial 2 │
│ SHOULD USE  exact 5 · partial 4                                      │
│ SHOULD MOVE inline 3 · style-block 1                                 │
│                                                                      │
│ ✖ 21 errors   ⚠ 15 warnings   15 files scanned                       │
│ dry run: 10 fixable — rerun without --dry to apply                   │
│ Time        6.0 ms                                                   │
╰──────────────────────────────────────────────────────────────────────╯
```

In a terminal, the error type is coloured (red for duplicate errors, yellow for
duplicate warnings, magenta for "should use", cyan for "should move"). Selectors
and class names are bold, suggestions green, context dim, and removable bits
struck through. `--brief` prints only the summary box.

## Pre-commit

In `--staged` mode, `tidy` indexes the **whole repository**, so a staged
component can still be matched against an unstaged stylesheet. It reports only
findings with at least one location in a staged file (from
`git diff --cached --name-only --diff-filter=ACMR`). It writes nothing unless you
pass `--fix`. After writing, it prints the `git add ...` command for re-staging.
File paths passed as arguments work the same way: those files are the report
scope, and the enclosing repo is the index. That is how lint-staged and
pre-commit.com call it.

### Plain git hook

`.git/hooks/pre-commit` (make it executable):

```sh
#!/bin/sh
exec tidy --staged
```

### husky + lint-staged

```json
{
  "scripts": { "prepare": "husky" },
  "lint-staged": {
    "*.{css,scss,less,html,jsx,tsx,vue,svelte,astro}": "tidy"
  }
}
```

`.husky/pre-commit`:

```sh
npx lint-staged
```

lint-staged passes the staged files as arguments, so `tidy` reports only on
them. It applies safe fixes, and lint-staged re-stages the changes. Use
`"tidy --dry"` to only report.

### pre-commit.com

```yaml
repos:
  - repo: https://github.com/<you>/tidy
    rev: v0.1.0
    hooks:
      - id: tidy          # runs `tidy --staged <files>`
```

## Using with AI agents

`--agent` prints plain text with no colours, tables or banners. It gives one
finding per line, sorted by file and line, with every location and a concrete,
mechanical fix:

```
ERROR use/exact src/components/Hero.tsx:4 | inline style {text-align:center;color:#333} equals .center-text (src/styles/global.css:14) | fix: remove the style attribute, add class "center-text" to className
WARN duplicate/props src/styles/global.css:37,src/styles/global.css:38 | .container sets margin twice (0 then 10px), first is overridden | fix: delete `margin: 0` at line 37
ERROR duplicate/classes src/App.tsx:11 | className="container mx-auto p-4 flex p-4 flex-col" repeats "p-4" | fix: set className="container mx-auto p-4 flex flex-col" (auto-fixable: run tidy without --dry)
SUMMARY errors=21 warnings=15 files=15 fixable=10 applied=0 time_ms=6.1
```

A clean run prints only `SUMMARY clean files=N time_ms=T`. `--agent --brief`
prints `count <category>/<sub>=N` lines plus the `SUMMARY` line. Exit codes and
fixing work the same as in normal mode.

A typical instruction for a coding agent:

> Run `tidy --agent --dry`. For each line, apply the action after `fix:`. Run
> `tidy` without `--dry` first to apply the ones marked auto-fixable. Repeat
> until it prints `SUMMARY clean`.

## Development

```sh
cargo test
cargo clippy --all-targets
cargo run -- fixtures/bad-site --dry      # compare with fixtures/bad-site/EXPECTED.md
```
