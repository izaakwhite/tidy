# tidy

**CSS reusability checker for pre-commit hooks.**

Website: https://izaakwhite.github.io/tidy/

`tidy` finds styling you have already written somewhere else: duplicated rules,
copy-pasted declaration blocks, repeated class tokens, and inline styles that
should use an existing class or move into a stylesheet. It scans stylesheets
(`.css .scss .less .pcss`, `.styl` best-effort) and markup or components
(`.html .htm .jsx .tsx .js .ts .vue .svelte .astro .php .erb .hbs .twig`,
including their `<style>` blocks) and matches them against each other.

It is not a linter or formatter; pair it with your own (stylelint, Prettier,
...) in the same hook.

## Quick start

```sh
npm i -D @izaakwhite/tidy     # or grab a prebuilt binary, see Install
npx tidy -n                   # report only
echo 'exec npx tidy -sq' > .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit
```

## Install

### npm, yarn, pnpm

```sh
npm i -D @izaakwhite/tidy
yarn add -D @izaakwhite/tidy
pnpm add -D @izaakwhite/tidy
```

`@izaakwhite/tidy` is a small launcher that runs the native binary from the
matching platform package, which the package manager picks through
`optionalDependencies`:

| Package | Platform |
|---|---|
| `@izaakwhite/tidy-win32-x64` | Windows x64 |
| `@izaakwhite/tidy-darwin-arm64` | macOS, Apple Silicon |
| `@izaakwhite/tidy-darwin-x64` | macOS, Intel |
| `@izaakwhite/tidy-linux-x64` | Linux x64, glibc |
| `@izaakwhite/tidy-linux-x64-musl` | Linux x64, musl (Alpine) |

There are no postinstall scripts. It needs Node 18 or newer. Installing with
`--omit=optional` (or `--no-optional`) skips the platform package, and then
`tidy` cannot start.

### Prebuilt binaries

Each release on the [Releases page](https://github.com/izaakwhite/tidy/releases)
has an archive per platform, each with a `.sha256` checksum.

| Platform | Archive |
|---|---|
| Windows 10/11 (x64) | `tidy-<version>-x86_64-pc-windows-msvc.zip` |
| macOS, Apple Silicon | `tidy-<version>-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `tidy-<version>-x86_64-apple-darwin.tar.gz` |
| Ubuntu 22.04+ / glibc Linux (x64) | `tidy-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Any x64 Linux (static, e.g. Alpine, containers) | `tidy-<version>-x86_64-unknown-linux-musl.tar.gz` |

Linux:

```sh
V=v0.4.0
T=x86_64-unknown-linux-gnu        # or x86_64-unknown-linux-musl
curl -fsSLO https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.tar.gz
curl -fsSLO https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.tar.gz.sha256
sha256sum -c tidy-$V-$T.tar.gz.sha256
tar xzf tidy-$V-$T.tar.gz
sudo install tidy-$V-$T/tidy /usr/local/bin/
```

> Some distros ship HTML Tidy as `/usr/bin/tidy`. `/usr/local/bin` comes first
> on the default PATH; check with `which tidy`.

macOS:

```sh
V=v0.4.0
T=aarch64-apple-darwin            # or x86_64-apple-darwin on Intel
curl -fsSLO https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.tar.gz
tar xzf tidy-$V-$T.tar.gz
xattr -d com.apple.quarantine tidy-$V-$T/tidy 2>/dev/null   # binary is unsigned
sudo install tidy-$V-$T/tidy /usr/local/bin/
```

Windows (PowerShell):

```powershell
$V = "v0.4.0"; $T = "x86_64-pc-windows-msvc"
Invoke-WebRequest "https://github.com/izaakwhite/tidy/releases/download/$V/tidy-$V-$T.zip" -OutFile tidy.zip
Expand-Archive tidy.zip -DestinationPath "$env:LOCALAPPDATA\tidy" -Force
# add "$env:LOCALAPPDATA\tidy\tidy-$V-$T" to your PATH
```

With the GitHub CLI: `gh release download v0.4.0 -R izaakwhite/tidy -p '*linux-gnu.tar.gz'`.

### cargo

```sh
cargo install --git https://github.com/izaakwhite/tidy     # build from source
cargo install --path .                                     # from a local checkout
```

## Usage

```
tidy [OPTIONS] [PATH]...        PATH defaults to "."
```

Without `-n`, `tidy` reports and applies safe fixes.

| Short | Long | Meaning |
|---|---|---|
| `-n` | `--dry` | Report only, write nothing (with `--update`: only check) |
| `-m[=SUBS]` | `--move` | "Should move" checks: `inline`, `style-block`, `important` |
| `-u[=SUBS]` | `--use` | "Should use" checks: `exact`, `partial` |
| `-d[=SUBS]` | `--duplicate` | Duplicate checks: `classes`, `selectors`, `blocks`, `props`, `partial`, `conflict` |
| `-r <0-1>` | `--threshold` | Similarity ratio for partial matches (default `0.75`) |
| `-k <N>` | `--min-decls` | Minimum declarations for duplicate blocks / partial matches (default `2`) |
| | `--single-use` | Also report `move/inline` for styles used only once |
| | `--sx-spacing <PX>` | MUI theme spacing unit for `sx` numbers (default `8`: `p: 2` is `16px`) |
| `-e <GLOB>` | `--exclude` | Skip paths (gitignore syntax, repeatable) |
| | `--include-generated` | Also scan minified files, see [Generated files](#generated-files) |
| | `--tw-prefix <P>` | Tailwind class prefix for `duplicate/conflict` (`tw-`, or `tw:` for v4) |
| `-s` | `--staged` | Pre-commit mode: report findings in staged files, fix and re-stage them |
| | `--baseline` | Record current findings, then report only new ones, see [Baseline](#baseline) |
| `-U` | `--unsafe-fixes` | Also apply suggested fixes (`use/exact`), see [Fix safety](#fix-safety) |
| `-S` | `--strict` | Warnings fail the run too |
| `-q` | `--quiet` | Print nothing when clean |
| `-b` | `--brief` | Only the summary box |
| `-t` | `--table` | Compact table per section instead of one box per finding |
| `-a` | `--agent` | Plain one-line-per-finding output for coding agents |
| `-T` | `--timings` | Break the elapsed time down by phase |
| `-C` | `--no-color` | No colours (`NO_COLOR` is honoured too) |
| | `--update` | Update tidy to the latest release, see [Updating](#updating) |
| `-V` | `--version` | Print the version |
| `-h` | `--help` | Help, with subcategories and examples |

With no `-m/-u/-d`, every check runs; a bare category flag runs all of its
subcategories. Subcategory lists need `=`, so a path can follow a bare flag.
Short flags combine:

```sh
tidy -d src                  # every duplicate check, on ./src
tidy -d=props,blocks src     # only those two
tidy -u=exact -m -n          # exact "should use" + all "should move", report only
tidy -mud -n                 # all three categories, same as no category flag
tidy -nq                     # report only, silent when clean
```

`.gitignore` is respected, and `node_modules`, `dist`, `build`, `target` and
`.git` are always skipped.

### Generated files

Minified files are neither indexed nor reported, even when staged or named on
the command line. A file counts as minified when:

- its name contains `.min.`, or
- it is a stylesheet or plain script (`.css .scss .less .pcss .styl .js .mjs
  .cjs`) of at least 1 KB whose lines average more than 250 bytes, not counting
  quoted strings and `url(...)`, so data URIs and SVG paths do not matter.

Markup, templates, components and TypeScript are only skipped by name. When
anything is skipped the summary says how many (`skipped=N` with `-a`).
`--include-generated` scans everything.

## Config file

Put shared settings in `tidy.toml`. It is looked for in the current directory
and then in each parent, up to the git root. Every key is optional:

```toml
exclude = ["vendor/**", "*.min.css"]
threshold = 0.8
min-decls = 3
sx-spacing = 4
tw-prefix = "tw-"
strict = true
unsafe-fixes = false
disable = ["duplicate/partial", "move"]
```

- A flag given on the command line wins over the file. `exclude` is added to
  any `-e`.
- `exclude` globs are relative to the directory holding `tidy.toml`.
- `disable` takes a category or `category/sub`. Naming a check on the command
  line runs it anyway: `-d=partial` overrides `duplicate/partial` and
  `duplicate`, and `-m` overrides `move`. A bare `-d` still honours a disabled
  `duplicate/partial`.
- `strict` and `unsafe-fixes` set to `true` cannot be switched off by a flag.
- Unknown keys, unknown check names and out-of-range values exit with `2`.

## Ignoring findings

A comment in any syntax the file supports silences findings:

```css
/* tidy-ignore-next-line duplicate/blocks */
.legacy-alert { color: red; margin: 0 }
```

```html
<!-- tidy-ignore-file move -->
```

- `tidy-ignore-next-line` covers findings on the line after the comment,
  `tidy-ignore-file` covers the whole file.
- Follow it with categories or `category/sub` names to limit it; with no names
  it covers every check. Text after `--` is a free-form reason.
- A finding with several locations is hidden when any one of them is covered.
  For `move/inline`, only the covered uses are left out.
  The class that a `use` finding points to is not one of its locations: put the
  comment at the inline style.
- `/* */`, `//`, `<!-- -->`, `{/* */}`, `<%# %>`, `{# #}` and `{{! }}` work.
- Ignored findings are not reported, counted or fixed. The summary shows how
  many were ignored.

## Baseline

To adopt tidy on a project that already has findings:

```sh
tidy --baseline                 # writes tidy-baseline.json, fixes nothing
git add tidy-baseline.json
```

- The file sits next to `tidy.toml`, or else at the git root.
- Later runs, `--staged` included, hide the recorded findings. They do not fail
  the run and are not auto-fixed. The summary shows how many were hidden.
- Findings are matched by check, file and content, not by line number, so
  moving code does not bring them back. A second copy of a recorded issue in the
  same file, or one more copy of a duplicated rule, is new.
- `--baseline` replaces the file and always records the whole project, so it
  cannot be combined with paths, `--staged`, `-d`, `-u` or `-m`. Checks turned off
  with `disable` are not recorded.
- A baseline that cannot be read exits with `2`.

## What it flags

| Category / sub | Severity | Fix | Example |
|---|---|---|---|
| `duplicate/classes` | error | safe | `class="btn btn primary"` → `class="btn primary"` |
| `duplicate/selectors` | error if the copies are identical, else warning | none | `.card-title` defined 3 times across 2 files (same `@media` context) |
| `duplicate/blocks` | error for the same selector, warning for different ones | none | `.alert-box` and `.old-alert` with identical declarations → `.alert-box, .old-alert { ... }` |
| `duplicate/props` | error (same value), warning (overridden) | safe, for the same value | `.warning { color: red; color: red }` |
| `duplicate/partial` | warning | none | Two rules sharing 4 of 5 declarations |
| `duplicate/conflict` | error (Tailwind, same family), warning (partial overlap, stylesheet classes) | none | `class="p-2 p-4"`; `class="card compact"` where `.card` and `.compact` set `padding` differently |
| `use/exact` | error | suggested | `style="text-align:center; color:#333"` equals `.center-text` |
| `use/partial` | warning | none | Inline style contains all of `.center-text` plus `font-weight: bold` |
| `move/inline` | warning | none | `style="margin-top: 37px"` matches no class and is repeated elsewhere |
| `move/style-block` | warning | none | `<style>` in `.html/.htm/.php/.erb/.hbs/.twig` (SFC styles in Vue, Svelte, Astro are fine) |
| `move/important` | warning | none | `.title { color: red !important }` beats `style={{ color: 'blue' }}` on the same element: the style is split across two places |

MUI `sx={{ ... }}` props in `.jsx/.tsx/.js/.ts` are checked like inline
styles and reported as `sx`: `sx={{ p: 2 }}` equal to `.pad-2 { padding: 16px }`
is `use/exact` ("use .pad-2 instead of sx"), and an `sx` that matches no class is
`move/inline` when repeated ("move to one shared class"). `sx` findings are always report-only,
even with `-U`.

`move/inline` reports only repeated styles: a class for a single use reuses
nothing. Inline styles and `sx` props that match no class and have the same
declarations (in any order) form one finding that lists every location; with
`--staged` or path arguments it is reported when any location is in scope.
Files that import a renderer without stylesheets (`react-native`, `next/og`,
`@vercel/og`, `satori`, `@react-pdf/renderer`, `@react-email/*`) are not
counted. `--single-use` also reports styles used once.

`duplicate/blocks` and `duplicate/partial` never suggest merging a rule whose
selector has a vendor-prefixed pseudo (`::-webkit-*`, `:-moz-*`, `::-ms-*`)
with a different selector, because browsers drop the whole rule when one
selector is unknown. Copies of the same selector are still reported.

`duplicate/props` skips deliberate fallbacks: vendor values
(`display: -webkit-box; display: flex`) and a later `var()`, `calc()`,
gradient, `clamp()`, `dvh` and similar. It also skips an opaque color followed
by a color with alpha (`rgba()`, `hsla()`, slash alpha, 4 or 8 digit hex), and
a value followed by the same value with alt text (`content: "#"; content: "#" / ""`).
The reverse order is still reported.

For an inline style with exactly one property, `use/*` skips classes that are
components: ones with nested or descendant rules, or other rules of their own
(states, `@media`, compound selectors, different declarations). `display: none`
is not turned into `.inset-list` when `.inset-list .nested` exists.

Commented-out markup is ignored: `<!-- -->`, `{{-- --}}` and `{{!-- --}}` (Blade,
Handlebars), `<%# %>` (ERB), `{# #}` (Twig) and `{/* */}` (JSX, Astro, Svelte).
`//` comments are not handled.

Scoped styles are compared only within their own file: CSS modules
(`*.module.css`), Vue `<style scoped>` / `<style module>`, and Svelte and Astro
`<style>` blocks.

Template tags, interpolations and string concatenation inside a class attribute
(`<%= x %>`, `<?php ... ?>`, `{{ x }}`, `'a ' + b`) are never read as class names,
and such an attribute is never auto-fixed. If it contains branches (`if`/`else`),
its duplicate and conflict checks are skipped.

`move/important` is a "style fight": a class rule uses `!important` to beat an
inline style on the same element and property, or an inline `!important` beats
a class rule. Keep the property in one place. `!important` on its own
(utilities, resets, third-party overrides) is never flagged.

`duplicate/conflict` looks at the classes of one element:

- **Tailwind**: two utilities in one family with the same variants and the same
  `!` flag (`p-2 p-4`, `md:p-2 md:p-4`, `text-red-500 text-blue-600`,
  `w-4 w-[3px]`) is an error. Only one applies, and Tailwind's CSS order picks
  it, not the class order. A partial overlap (`p-4 px-2`, `m-2 mt-4`,
  `inset-0 top-2`, `rounded rounded-t-lg`) is a warning that names the shared
  sides, because refining one side is often intended. `!p-4 p-2` is not
  reported: the important one wins on purpose.
- **Stylesheets**: two non-Tailwind classes whose simple `.name` rules (same
  `@media` context) set one property to different values is a warning. In the
  same file, the later rule wins and the warning says so. Across files, the
  result depends on stylesheet load order. Equal values are left to the other
  duplicate checks, and so is a lone `!important`, which picks the winner on
  purpose. Pairs that override on purpose are skipped: one name is the other
  plus a modifier suffix (`btn` / `btn--large`, `btn-large`, `card_compact`),
  either one is a state class (`is-*`, `has-*`, `active`, `disabled`,
  `selected`, ...), or a compound selector such as `.card.compact` already
  handles the pair.

### Fix safety

- **Safe** fixes cannot change how the page renders, so they are applied on
  every run, `--staged` included, unless you pass `-n`. That covers removing a
  repeated class token (order kept) and removing the earlier of two identical
  declarations (the later one already wins), together with its `;` and line.
- **Suggested** fixes may change rendering and are applied only with `-U`.
  `use/exact` swaps `style="..."` for the matching class. An inline style beats
  the specificity of any selector, so the class can lose to another rule, or its
  stylesheet may not be loaded on that page. JSX `style={{...}}` is always
  report-only.

Boxes are tagged `(fixable)`, `(suggested fix)` or `(fixed)`.

## Output

Every finding gets its own box with the code in context: file and position,
two lines around it, and carets under the exact span. Findings with several
locations show a snippet per location (up to three, then `path:line` for the
rest; long lists end in `and N more`, while `-a` always lists every
location), and `use/*` boxes also show the class they match. Boxes follow the
terminal width, up to 120 columns, and long lines are cut with `…`. One box per
section from `COLUMNS=90 tidy fixtures/bad-site -n -C`:

```
DUPLICATE STYLING (30) ───────────────────────────────────────────────────────────────────

╭─ DUPLICATE › props ────────────────────────────────────────────────────────── warning ─╮
│ .container sets margin twice (0 then 10px)                                             │
│                                                                                        │
│   fixtures/bad-site/src/styles/global.css:37:3                                         │
│   36 │ .container {                                                                    │
│   37 │   margin: 0;                                                                    │
│      │   ^^^^^^^^^ overridden                                                          │
│   38 │   margin: 10px;                                                                 │
│      │   ^^^^^^^^^^^^ wins                                                             │
│   39 │   max-width: 1200px;                                                            │
│   40 │ }                                                                               │
│                                                                                        │
│ → overridden: delete margin: 0 at line 37                                              │
╰────────────────────────────────────────────────────────────────────────────────────────╯

SHOULD USE AN EXISTING CLASS (14) ────────────────────────────────────────────────────────

╭─ SHOULD USE › exact ─────────────────────────────────────────────────────────── error ─╮
│ inline style is identical to .center-text                                              │
│                                                                                        │
│   fixtures/bad-site/index.html:17:31                                                   │
│   15 │   </head>                                                                       │
│   16 │   <body>                                                                        │
│   17 │     <div class="announcement" style="text-align:center; color:#333">Free shipp… │
│      │                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^             │
│      │                               same as .center-text                              │
│   18 │     <noscript>                                                                  │
│   19 │       <div class="card shadow card">                                            │
│   ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄ │
│   fixtures/bad-site/src/styles/global.css:14:1                                         │
│   12 │ }                                                                               │
│   13 │                                                                                 │
│   14 │ .center-text {                                                                  │
│      │ ^^^^^^^^^^^^ defined here                                                       │
│   15 │   text-align: center;                                                           │
│   16 │   color: #333;                                                                  │
│                                                                                        │
│ → use .center-text                                                     (suggested fix) │
╰────────────────────────────────────────────────────────────────────────────────────────╯

SHOULD MOVE TO A STYLESHEET (8) ──────────────────────────────────────────────────────────

╭─ SHOULD MOVE › inline ─────────────────────────────────────────────────────── warning ─╮
│ inline style and sx {letter-spacing:0.2em;text-transform:uppercase} matches no         │
│ existing class: 3 uses in 1 file                                                       │
│                                                                                        │
│   fixtures/bad-site/src/components/Repeated.tsx:6:13                                   │
│    4 │   return (                                                                      │
│    5 │     <section>                                                                   │
│    6 │       <span style={{ letterSpacing: '0.2em', textTransform: 'uppercase' }}>New… │
│      │             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^      │
│      │             no matching class                                                   │
│    7 │       <span style={{ textTransform: 'uppercase', letterSpacing: '0.2em' }}>Sal… │
│      │             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^      │
│      │             no matching class                                                   │
│    8 │       <Box sx={{ letterSpacing: '0.2em', textTransform: 'uppercase' }}>Soon</B… │
│      │            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^          │
│      │            no matching class                                                    │
│    9 │     </section>                                                                  │
│   10 │   );                                                                            │
│                                                                                        │
│ → move { letter-spacing: 0.2em; text-transform: uppercase } to one shared class        │
╰────────────────────────────────────────────────────────────────────────────────────────╯

╭────────────────────────────────────────────────────────────────────────────────────╮
│ tidy summary                                                                       │
│                                                                                    │
│ DUPLICATE    classes 8 · selectors 5 · blocks 3 · props 5 · partial 2 · conflict 7 │
│ SHOULD USE   exact 9 · partial 5                                                   │
│ SHOULD MOVE  inline 1 · style-block 1 · important 6                                │
│                                                                                    │
│ Result       29 errors · 23 warnings · 22 files scanned                            │
│ Fixes        dry run: 11 safe, 2 suggested (rerun without -n)                      │
│ Time         13.3 ms                                                               │
╰────────────────────────────────────────────────────────────────────────────────────╯
```

In a terminal the category sets the colour of the banner, box title and carets
(red: duplicate error, yellow: duplicate warning, pink: should use, cyan:
should move); suggestions are green.

- `-t` prints the older compact table per section instead.
- `-b` prints only the summary box.
- `-a` prints plain text for coding agents, see [Using with AI agents](#using-with-ai-agents).

## Pre-commit

`tidy -s` (`--staged`) reports only findings with a location in a staged file
(`git diff --cached --name-only --diff-filter=ACMR`), but indexes the whole
repository, so a staged component is still matched against an unstaged
stylesheet.

Safe fixes are applied and the fixed files re-staged (`git add`), so the commit
contains the fix. A staged file that also has unstaged changes is left
untouched, since re-staging it would commit work in progress; tidy reports its
findings and prints `skipped auto-fix for <file> (has unstaged changes); stage
or stash them and re-run`. Use `-n` for a report-only hook.

| Exit code | Meaning |
|---|---|
| `0` | Clean, warnings only, or every error was fixed (and re-staged) |
| `1` | Errors remain; with `-S`, any finding |
| `2` | Usage, IO or network error |

File paths passed as arguments work the same way: they are the report scope and
the enclosing repository is the index. lint-staged and pre-commit.com call it
like that.

Plain git hook, `.git/hooks/pre-commit` (make it executable):

```sh
#!/bin/sh
exec tidy -sq
```

husky + lint-staged:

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

lint-staged passes the staged files as arguments and re-stages what `tidy`
fixes. Use `"tidy -n"` to only report.

pre-commit.com:

```yaml
repos:
  - repo: https://github.com/izaakwhite/tidy
    rev: v0.4.0
    hooks:
      - id: tidy          # runs `tidy --staged <files>`
```

## Using with AI agents

`tidy -na` prints one finding per line, sorted by file and line, with every
location and a mechanical fix, then a `SUMMARY` line. The output is plain ASCII:

```
ERROR use/exact index.html:17 | inline style {text-align:center;color:#333} equals .center-text (src/styles/global.css:14) | fix: remove the style attribute, add class "center-text" to class (suggested fix: rerun with --unsafe-fixes)
ERROR duplicate/classes src/App.tsx:11 | className="container mx-auto p-4 flex p-4 flex-col" repeats "p-4" | fix: set className="container mx-auto p-4 flex flex-col" (auto-fixable: run tidy without --dry)
SUMMARY errors=29 warnings=23 files=22 fixable=11 suggested=2 applied=0 time_ms=21.9
```

Fixes that were written come first as `FIXED <path:line> | <what>` (plus
`(re-staged)` with `-s`). A clean run prints `SUMMARY clean files=N time_ms=T`,
and `-ab` prints `count <category>/<sub>=N` lines plus `SUMMARY`.

A typical instruction for a coding agent:

> Run `tidy -na`. Run `tidy` once to apply the fixes marked auto-fixable, then
> for each remaining line apply the action after `fix:`. Repeat until it prints
> `SUMMARY clean`.

## Updating

```sh
tidy --update        # install the latest release over this binary
tidy --update -n     # only check whether a newer release exists
```

`--update` prints the current and latest versions. If they differ, it downloads
the archive built for the same target as the running binary, checks its
SHA256 against the release's `.sha256` file, and swaps the binary in place. It
uses the system's own tools: `curl` (bundled with Windows 10+, macOS and most
Linux distributions), else PowerShell on Windows or `wget` elsewhere, and
`tar`. It is the only thing that touches the network; normal runs and hooks stay
offline. Errors exit with `2`.

- npm installs are not replaced; update them with
  `npm i -D @izaakwhite/tidy@latest` (or the yarn/pnpm equivalent).
- cargo installs can update either way, or with
  `cargo install --git https://github.com/izaakwhite/tidy`.

## How matching works

- Values are normalised before comparison: lower-case properties, collapsed
  whitespace, lower-case hex colours, canonical `!important`, and comma and
  parenthesis spacing. JSX style objects are converted (`fontSize: 14` becomes
  `font-size: 14px`; unitless properties stay bare).
- MUI `sx` objects are translated to CSS first. camelCase keys become
  kebab-case; `m/mt/mr/mb/ml/mx/my` and `p/pt/pr/pb/pl/px/py` expand to
  `margin*`/`padding*` (`mx` sets `margin-left` and `margin-right`), and
  `bgcolor` becomes `background-color`. Numbers follow the default MUI theme:
  spacing keys (`m*`, `p*`, `margin*`, `padding*`, `gap`, `rowGap`,
  `columnGap`) are `n × 8px` (`--sx-spacing`), sizes (`width`, `height`,
  `min/max*`) are a percentage for `0 < n ≤ 1` and px otherwise,
  `borderRadius` is `n × 4px`, `border: 1` is `1px solid`, unitless
  properties (`opacity`, `zIndex`, `flexGrow`, `fontWeight`, `lineHeight`)
  stay bare and anything else gets `px`. An `sx` with theme tokens
  (`'primary.main'`, `'text.secondary'`, `'divider'`), callbacks, responsive
  values (`{ xs: 1, md: 2 }` or arrays), variables or `${}` templates is
  skipped entirely. Nested selector keys (`'&:hover'`, `'& .child'`,
  `'@media ...'`) are ignored and the remaining top-level declarations are
  still checked; the finding then says "nested selectors ignored".
- Similarity is `shared declarations / union of property names`, so two
  5-property rules that differ in one value score 4/5 = 0.8. Partial matches
  need a score of at least `-r` (default `0.75`) and at least 3 shared
  declarations; blocks and partial matches need at least `-k` declarations
  (default `2`).
- `use/exact` only matches single-class rules (`.name { }`) outside any
  at-rule. Selectors are compared together with their `@media` / `@supports`
  context.
- Skipped: dynamic styles (any non-literal JSX or template value), comments
  (`/* */`, plus `//` in SCSS/Less), `@keyframes`, `@font-face` and `@import`.
  SCSS `&` nesting is resolved.
- `move/important` links an inline style to the `class`/`className` attribute
  of the same tag (HTML, JSX/TSX, Vue, Svelte; quotes and `{...}` expressions
  are honoured, and an element with two class attributes is skipped). A rule
  matches when the last compound of its selector holds the element's classes
  (`.title`, `.card .title`, `div.title`, `.title:hover`). Pseudo-class
  variants are reported as lower confidence, naming the state; pseudo-elements
  are ignored. Only the same property counts (`margin` does not fight
  `margin-top`). When the class reaches the element through an expression
  (`className={cx('banner', x)}`, `styles.banner`, `:class`, `class:banner`),
  the finding is reported once at the `!important` rule.
- Tailwind families (`duplicate/conflict`) come from a compact table modelled
  on tailwind-merge's class groups: spacing, sizing, text size, colour and
  alignment, font weight and family, leading, tracking, background, border,
  ring and shadow colours, border width, radius, shadow, opacity, display,
  position, inset, z-index, overflow, and flex and grid alignment. Variant
  stacks are compared as sets (`dark:md:` = `md:dark:`). `!p-4` and `p-4!`,
  negative values (`-mt-2`), arbitrary values (`p-[3px]`, `bg-[#fff]`) and
  arbitrary properties (`[color:red]`, one family per property) are understood.
  Set a prefix with `--tw-prefix tw-` (v3) or `--tw-prefix tw:` (v4). Unknown
  or custom classes are never reported.

## Development

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- fixtures/bad-site -n
```

`fixtures/bad-site` is a deliberately messy site for trying changes; its
`EXPECTED.md` lists every finding. Always run it with `-n`, otherwise tidy fixes
the fixture.

Releases: push a `vX.Y.Z` tag. The release workflow builds and tests every
target, publishes the archives and checksums as a GitHub Release, and publishes
the npm packages (when the `NPM_TOKEN` secret is set).

## License

MIT
