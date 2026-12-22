# bad-site: expected `tidy` findings

Fixture for the `tidy` CSS analyzer. Line numbers are 1-based and were checked after the files were written.
Paths are relative to `fixtures/bad-site/`.

## Planted issues

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| 1 | duplicate/classes | index.html | 19 | `class="card shadow card"`: `card` appears twice |
| 2 | duplicate/classes | index.html | 27 | `class="min-h-screen flex min-h-screen"`: Tailwind `min-h-screen` appears twice |
| 3 | duplicate/classes | src/App.tsx | 11 | `className="container mx-auto p-4 flex p-4 flex-col"`: `p-4` appears twice |
| 4 | duplicate/classes | src/App.tsx | 13 | `className="grid grid-cols-3 gap-6 grid-cols-3"`: `grid-cols-3` appears twice |
| 5 | duplicate/classes | src/components/Header.tsx | 12 | `className="site-link site-link"` |
| 6 | duplicate/classes | src/components/Header.tsx | 13 | `className="btn btn primary"`: `btn` appears twice |
| 7 | duplicate/classes | src/components/Card.tsx | 9 | `className="card card p-4 shadow"` |
| 8 | duplicate/classes | src/components/Card.tsx | 11 | `className="text-gray-600 text-sm text-gray-600"` |
| 9 | duplicate/selectors | src/styles/global.css:24 + src/styles/components.css:7 | 24 / 7 | `.btn` defined in two files |
| 10 | duplicate/selectors | src/styles/components.css | 24, 29 | `.card-title` defined twice in the same file |
| 11 | duplicate/selectors | src/styles/legacy.css | 3 | `.card-title` defined a third time, in another file (see #10) |
| 12 | duplicate/selectors | src/styles/components.css | 71, 77 | `.footer-links` defined twice in the same file. The bodies are identical, so this is also #16 |
| 13 | duplicate/selectors | src/styles/global.css | 55-59, 61-65 | Two identical `@media (max-width: 768px) { .container { padding: 0 16px } }` blocks |
| 14 | duplicate/selectors | src/styles/components.css:57 + src/styles/theme.scss:17 | 57 / 17 | `.badge` defined in a .css and a .scss file, with identical bodies (also #17) |
| 15 | duplicate/blocks | src/styles/global.css:48, src/styles/components.css:34, src/styles/legacy.css:8 | 48 / 34 / 8 | `.alert-box`, `.notice-panel` and `.old-alert` have the same 4 declarations (background, border, padding, border-radius). `.notice-panel` lists them in a different order |
| 16 | duplicate/blocks | src/styles/components.css | 71 / 77 | `.footer-links` x2 with identical bodies (same-selector case) |
| 17 | duplicate/blocks | src/styles/components.css:57 + src/styles/theme.scss:17 | 57 / 17 | `.badge` bodies are identical (4 props) |
| 18 | duplicate/props | src/styles/global.css | 31-32 | `.warning`: `color: red; color: red;` (same value repeated) |
| 19 | duplicate/props | src/styles/global.css | 37-38 | `.container`: `margin: 0; margin: 10px;` (value overridden) |
| 20 | duplicate/props | src/styles/legacy.css | 32-33 | `.legacy-btn`: `border: none` repeated |
| 21 | duplicate/props | src/styles/legacy.css | 34-35 | `.legacy-btn`: `padding: 4px; padding: 6px;` (value overridden) |
| 22 | duplicate/props | src/styles/theme.scss | 25-26 | `.theme-accent`: `color: $primary` repeated (SCSS variable value) |
| 23 | duplicate/partial | src/styles/components.css | 41 / 49 | `.price-tag` and `.price-tag-featured` share 4 of 5 declarations (only letter-spacing differs) |
| 24 | duplicate/partial | src/styles/legacy.css | 15 / 23 | `.legacy-heading` and `.legacy-title` share 4 of 5 (only margin differs) |
| 25 | duplicate/partial (weak, optional) | src/styles/global.css:24 + src/styles/components.css:7 | 24 / 7 | The two `.btn` rules share 2 of 3 declarations (padding, border-radius) |
| 26 | use/exact | index.html | 17 | `style="text-align:center; color:#333"` equals `.center-text` (global.css:14). No spaces |
| 27 | use/exact | index.html | 20 | `style="COLOR: #333 ;  Text-Align : center;"` equals `.center-text`. Upper/mixed case, reordered, odd spacing, trailing `;` |
| 28 | use/exact | src/components/Hero.tsx | 4 | `style={{ textAlign: 'center', color: '#333' }}` equals `.center-text` (JSX camelCase) |
| 29 | use/exact | src/components/Footer.tsx | 8 | `style={{ fontSize: '14px', color: '#6B7280' }}` equals `.muted` (global.css:19). Uppercase hex, reordered |
| 30 | use/exact | src/components/Card.tsx | 15 | `style={{ textAlign: 'right' }}` equals `.text-right` (legacy.css:44). One property |
| 31 | use/partial (superset) | index.html | 21 | `.center-text` props plus `font-weight: bold` |
| 32 | use/partial (superset) | src/components/Hero.tsx | 7 | `.center-text` props (reordered) plus `fontSize: '18px'` |
| 33 | use/partial (subset) | index.html | 22 | `background`, `border` and `padding` only: `.alert-box`/`.notice-panel`/`.old-alert` minus `border-radius` |
| 34 | use/partial (subset) | src/components/Hero.tsx | 10 | `display:flex; flex-direction:column; align-items:center`: `.hero-box` (components.css:64) minus `gap` |
| 35 | move/inline (`--single-use` only) | index.html | 23 | `style="margin-top: 37px; opacity: 0.85"` matches no class |
| 36 | move/inline (`--single-use` only) | src/components/Header.tsx | 5 | `style={{ zIndex: 50, backdropFilter: 'blur(4px)' }}` matches nothing (numeric JSX value) |
| 37 | move/inline (`--single-use` only) | src/components/Pricing.tsx | 15 | `style={{ fontStyle: 'italic', marginLeft: '3px' }}` matches nothing |
| 38 | move/inline: SKIP (dynamic) | src/components/Card.tsx | 13 | `style={{ width: \`${progress}%\` }}` uses a template literal, so it should be skipped or marked dynamic and not flagged |
| 39 | move/style-block | index.html | 7-14 | `<style>` block in the HTML head (`.announcement`). It contains a commented-out `.card` that must be ignored |

## Clean / should-not-flag

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| C1 | clean/should-not-flag | src/styles/global.css | 6 | Comment `/* .btn { color: red; background: blue; } */`: fake selector inside a comment |
| C2 | clean/should-not-flag | src/styles/components.css | 2-5 | Multi-line comment with fake `.card-title` and `.hero-banner` rules |
| C3 | clean/should-not-flag | src/styles/theme.scss | 5 | SCSS `//` line comment with fake `.badge` rule |
| C4 | clean/should-not-flag | index.html | 13 | Fake `.card` rule inside a CSS comment in the `<style>` block |
| C5 | clean/should-not-flag | src/styles/global.css | 43-44 | `.clamp`: `display: -webkit-box; display: flex;` is a legit vendor fallback, not a duplicate prop |
| C6 | clean/should-not-flag | src/styles/global.css | 8, 14, 19, 67 | `body`, `.center-text`, `.muted`, `.site-link` are unique rules (some are targets of use/* hits but not duplicates themselves) |
| C7 | clean/should-not-flag | src/styles/components.css | 13, 18, 64 | `.btn-primary`, `.card`, `.hero-box` are unique |
| C8 | clean/should-not-flag | src/styles/legacy.css | 39, 44 | `.flex-row`, `.text-right` are unique |
| C9 | clean/should-not-flag | src/styles/theme.scss | 7-15, 29 | `.theme-surface` (with nested `&:hover`), `.theme-ok` |
| C10 | clean/should-not-flag | src/styles/global.css | 1-3 | `@tailwind` directives |
| C11 | clean/should-not-flag | src/App.tsx | 9 | `className="flex flex-col min-h-screen"`: `flex` and `flex-col` are different classes, not dupes |
| C12 | clean/should-not-flag | src/components/Header.tsx | 4, 7, 10, 11 | Clean className lists |
| C13 | clean/should-not-flag | src/components/Hero.tsx | 3, 11, 12 | `hero-box py-16`, `btn btn-primary` (`btn` and `btn-primary` are different classes), `muted` |
| C14 | clean/should-not-flag | src/components/Card.tsx | 10, 12, 13 | Clean classNames (line 13's style is the dynamic skip) |
| C15 | clean/should-not-flag | src/components/Pricing.tsx | 8-14 | Clean classNames |
| C16 | clean/should-not-flag | src/components/Footer.tsx | 3-6, 9 | Clean classNames |
| C17 | clean/should-not-flag | index.html | 17, 24 | `class="announcement"`, `class="muted"` (line 17's inline style is #26) |

## Counts

| Category | Count |
|----------|-------|
| duplicate/classes | 8 |
| duplicate/selectors | 6 (#9-#14; #10/#11 are one selector in 3 places) |
| duplicate/blocks | 3 groups (#15-#17) |
| duplicate/props | 5 |
| duplicate/partial | 2 strong + 1 weak/optional |
| use/exact | 5 |
| use/partial | 4 (2 superset, 2 subset) |
| move/inline | 0 by default (3 with `--single-use`) + 1 dynamic skip |
| move/style-block | 1 |
| clean/should-not-flag | 17 entries |

## sx prop (SxPanel.tsx)

MUI `sx={{ ... }}` objects in `src/components/SxPanel.tsx`, translated with the default theme (spacing 8px). `src/styles/sx.css` adds `.pad-2` as a target and creates no other findings. These are on top of the counts above.

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| S1 | use/exact | src/components/SxPanel.tsx | 6 | `sx={{ textAlign: 'center', color: '#333' }}` equals `.center-text` (global.css:14) |
| S2 | use/exact | src/components/SxPanel.tsx | 7 | `sx={{ display: 'flex', gap: 1 }}`: `gap: 1` is 8px, so it equals `.flex-row` (legacy.css:39) |
| S3 | use/partial (superset) | src/components/SxPanel.tsx | 10 | `sx={{ color: '#6B7280', fontSize: 14, fontWeight: 500 }}`: `.muted` plus `font-weight: 500` (`fontSize: 14` is 14px) |
| S4 | use/exact | src/components/SxPanel.tsx | 11 | `sx={{ p: 2 }}` is `padding: 16px`, equal to `.pad-2` (sx.css:3) |
| S5 | move/inline (`--single-use` only) | src/components/SxPanel.tsx | 12 | `sx={{ mt: 3, mx: 'auto', maxWidth: 0.5 }}` is `margin-top: 24px; margin-left: auto; margin-right: auto; max-width: 50%`, matches nothing |
| S6 | SKIP (dynamic) | src/components/SxPanel.tsx | 13 | `sx={{ color: 'text.secondary', p: { xs: 1, md: 2 } }}`: palette token and responsive value, the whole sx is skipped |
| S7 | SKIP (dynamic) | src/components/SxPanel.tsx | 14 | `sx={{ bgcolor: active ? '#fff' : '#000' }}`: expression value, skipped |
| S8 | use/exact (nested ignored) | src/components/SxPanel.tsx | 15 | `sx={{ textAlign: 'right', '&:hover': { ... } }}`: the `&:hover` entry is ignored, `text-align: right` equals `.text-right` (legacy.css:44); the message says "nested selectors ignored" |
| S9 | clean/should-not-flag | src/components/SxPanel.tsx | 16 | `sx={{ '&:hover': { opacity: 0.8 } }}`: only nested selectors, nothing left to check |
| S10 | clean/should-not-flag | src/components/SxPanel.tsx | 5 | `className="sx-panel"` |

sx findings are report-only: none of them has a fix, even with `-U`.

| Category | Count (sx only) |
|----------|-----------------|
| use/exact | 4 (S1, S2, S4, S8) |
| use/partial | 1 (S3) |
| move/inline | 0 by default (1 with `--single-use`: S5) + 2 dynamic skips |

## style fights / !important (StyleFight.tsx, fight.css)

`move/important` flags a stylesheet `!important` that fights an inline style over the same property on the same element (or an inline `!important` that beats a class rule). `!important` on its own is never flagged. The files existing before this section contain no `!important` at all, so they have no genuine style fights, and the counts above are unchanged. Paths are relative to `fixtures/bad-site/`.

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| I1 | move/important | src/components/StyleFight.tsx:6 + src/styles/fight.css:4 | 6 / 4 | `.fight-title { color: #b91c1c !important }` beats inline `color: '#1d4ed8'` on the same `<h2>` |
| I2 | move/important (descendant) | src/components/StyleFight.tsx:7 + src/styles/fight.css:9 | 7 / 9 | `.fight-panel .fight-label { font-weight: 700 !important }` beats inline `fontWeight: 400` (last compound `.fight-label`) |
| I3 | move/important (compound) | src/components/StyleFight.tsx:8 + src/styles/fight.css:13 | 8 / 13 | `span.fight-tag { border-radius: 9999px !important }` beats inline `borderRadius: '4px'` on a `<span>` |
| I4 | move/important (:hover, lower confidence) | src/components/StyleFight.tsx:12 + src/styles/fight.css:17 | 12 / 17 | `.fight-link:hover { text-decoration: underline !important }` vs inline `textDecoration: 'none'` on a multi-line `<a>` tag; reported "only while :hover" |
| I5 | move/important (inline !important) | src/components/StyleFight.tsx:16 + src/styles/fight.css:21 | 16 / 21 | inline `color: '#0f766e !important'` beats `.fight-note { color: #334155 }` |
| I6 | move/important (rule-only) | src/styles/fight.css:26 + src/components/StyleFight.tsx:17 | 26 / 17 | `.fight-banner { background: #fef3c7 !important }` beats inline `background` on an element that gets `fight-banner` through `className={cx(...)}`. Reported at the rule first |
| I7 | move/inline (side effect, `--single-use` only) | src/components/StyleFight.tsx | 6, 7, 8, 12, 16, 17, 20, 22 | Every literal inline style in StyleFight.tsx matches no class, so each is also a `move/inline` (8 findings); all differ, so none by default |

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| IC1 | clean/should-not-flag (important) | src/components/StyleFight.tsx:20 + src/styles/fight.css:30 | 20 / 30 | `.fight-card { padding: 24px !important }`: the inline style sets `color`, not `padding` |
| IC2 | clean/should-not-flag (important) | src/components/StyleFight.tsx:21 + src/styles/fight.css:36 | 21 / 36 | `.u-hidden { display: none !important }`: an `!important` utility with no inline style |
| IC3 | clean/should-not-flag (important) | src/components/StyleFight.tsx | 22 | Inline `color` on a `<p>` with no class; `.fight-title`'s `!important` color does not apply |

Counts with these files: move/important 6, move/inline +0 by default (+8 with `--single-use`). Every other count is unchanged by this section.

## class conflicts (ConflictBadge.tsx)

Classes on one element that set the same thing (`duplicate/conflict`). The stylesheet cases use `src/styles/conflict.css`. Paths are relative to `fixtures/bad-site/`.

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| 40 | duplicate/conflict (error) | src/components/ConflictBadge.tsx | 4 | `p-2 p-4`: both set padding |
| 41 | duplicate/conflict (error) | src/components/ConflictBadge.tsx | 5 | `md:p-2 md:p-4`: same family, same variant |
| 42 | duplicate/conflict (warning, partial) | src/components/ConflictBadge.tsx | 6 | `p-4 px-2`: overlap on padding-left and padding-right |
| 43 | duplicate/conflict (error) | src/components/ConflictBadge.tsx | 7 | `text-red-500 text-blue-600`: both set text colour |
| 44 | duplicate/conflict (error) | src/components/ConflictBadge.tsx | 8 | `!w-4 !w-[3px]`: important and arbitrary width |
| 45 | duplicate/conflict (warning) | src/components/ConflictBadge.tsx + src/styles/conflict.css:1 / 6 (rule lines) | 9 | `pill tag-tight`: both set padding, same file, so `.tag-tight` wins (later) |
| 46 | duplicate/conflict (warning) | src/components/ConflictBadge.tsx + src/styles/components.css:18 / src/styles/conflict.css:11 (rule lines) | 10 | `card frame`: both set border-radius in different files, so the result depends on load order |
| C18 | clean/should-not-flag | src/components/ConflictBadge.tsx | 3 | `flex items-center justify-between`: different families |
| C19 | clean/should-not-flag | src/components/ConflictBadge.tsx | 11 | `p-2 md:p-4`: different variants |
| C20 | clean/should-not-flag | src/components/ConflictBadge.tsx | 12 | `text-sm text-red-500`: size vs colour |
| C21 | clean/should-not-flag | src/components/ConflictBadge.tsx | 13 | `btn btn--large`: `.btn--large` (conflict.css:16) is a modifier of `.btn`, which is exempt |
| C22 | clean/should-not-flag | src/components/ConflictBadge.tsx | 14 | `px-2 py-4`: different sides |

The other fixture files have no class conflicts. The duplicate `p-4` / `grid-cols-3` / `text-gray-600` tokens are `duplicate/classes`, and `btn btn-primary` is a modifier pair.

Count: duplicate/conflict 7 (4 errors, 3 warnings). All other counts are unchanged.

## repeated styles (Repeated.tsx)

`move/inline` reports a style that matches no class only when the same declarations are used at least twice. Paths are relative to `fixtures/bad-site/`.

| # | Category | File | Line | Description |
|---|----------|------|------|-------------|
| R1 | move/inline | src/components/Repeated.tsx | 6, 7, 8 | Two `style={{ ... }}` (in different order) and one `sx={{ ... }}` with `letter-spacing: 0.2em; text-transform: uppercase`: one finding with 3 locations |

Count: move/inline 1 by default, 13 with `--single-use` (the 12 single-use styles above plus R1).
