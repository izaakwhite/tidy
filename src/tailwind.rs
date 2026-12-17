
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Utility<'t> {
    pub token: &'t str,
    pub variants: Vec<&'t str>,
    pub important: bool,
    pub label: String,
    pub atoms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlap {
    None,
    Full,
    Partial(Vec<String>),
}

impl Utility<'_> {
    pub fn overlap(&self, other: &Utility) -> Overlap {
        if self.variants != other.variants || self.important != other.important {
            return Overlap::None;
        }
        let (mut a, mut b) = (self.atoms.clone(), other.atoms.clone());
        a.sort();
        b.sort();
        if a == b {
            return Overlap::Full;
        }
        let shared: Vec<String> = self.atoms.iter().filter(|x| other.atoms.contains(x)).cloned().collect();
        if shared.is_empty() { Overlap::None } else { Overlap::Partial(shared) }
    }
}


#[derive(Debug, Clone, Copy)]
enum Val {
    Spacing,
    Margin,
    Inset,
    Size,
    Color,
    FontSize,
    Keys(&'static [&'static str]),
    KeysNum(&'static [&'static str]),
    Width,
    Shadow,
}

const PALETTE: &[&str] = &[
    "slate", "gray", "zinc", "neutral", "stone", "red", "orange", "amber", "yellow", "lime", "green", "emerald",
    "teal", "cyan", "sky", "blue", "indigo", "violet", "purple", "fuchsia", "pink", "rose",
];
const SHADES: &[&str] = &["50", "100", "200", "300", "400", "500", "600", "700", "800", "900", "950"];
const SIZE_KEYS: &[&str] = &[
    "auto", "full", "screen", "svw", "lvw", "dvw", "svh", "lvh", "dvh", "min", "max", "fit", "none", "px", "xs", "sm",
    "md", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "prose", "screen-sm", "screen-md", "screen-lg",
    "screen-xl", "screen-2xl",
];
const FONT_SIZES: &[&str] =
    &["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "8xl", "9xl"];
const RADII: &[&str] = &["none", "sm", "md", "lg", "xl", "2xl", "3xl", "full"];

fn is_num(v: &str) -> bool {
    !v.is_empty()
        && v.chars().all(|c| c.is_ascii_digit() || c == '.')
        && v.matches('.').count() <= 1
        && !v.starts_with('.')
        && !v.ends_with('.')
}

fn is_digits(v: &str) -> bool {
    !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
}

fn is_fraction(v: &str) -> bool {
    v.split_once('/').is_some_and(|(a, b)| is_digits(a) && is_digits(b))
}

fn arb(v: &str) -> Option<&str> {
    v.strip_prefix('[')?.strip_suffix(']').filter(|i| !i.is_empty())
}

fn arb_color(inner: &str) -> bool {
    ["#", "rgb(", "rgba(", "hsl(", "hsla(", "oklch(", "oklab(", "color:"].iter().any(|p| inner.starts_with(p))
}

fn arb_len(inner: &str) -> bool {
    let first = inner.trim_start_matches('-').chars().next();
    first.is_some_and(|c| c.is_ascii_digit() || c == '.')
        || ["length:", "calc(", "min(", "max(", "clamp("].iter().any(|p| inner.starts_with(p))
}

fn is_color(v: &str) -> bool {
    let (c, alpha) = if v.starts_with('[') {
        let Some(close) = v.find(']') else { return false };
        match &v[close + 1..] {
            "" => (&v[..=close], None),
            rest => match rest.strip_prefix('/') {
                Some(a) => (&v[..=close], Some(a)),
                None => return false,
            },
        }
    } else {
        match v.split_once('/') {
            Some((c, a)) => (c, Some(a)),
            None => (v, None),
        }
    };
    if let Some(a) = alpha
        && !(is_num(a) || arb(a).is_some())
    {
        return false;
    }
    if let Some(inner) = arb(c) {
        return arb_color(inner);
    }
    if matches!(c, "black" | "white" | "transparent" | "current" | "inherit") {
        return true;
    }
    c.rsplit_once('-').is_some_and(|(name, shade)| PALETTE.contains(&name) && SHADES.contains(&shade))
}

impl Val {
    fn accepts(self, v: &str) -> bool {
        let a = arb(v);
        match self {
            Val::Spacing => is_num(v) || v == "px" || a.is_some(),
            Val::Margin => is_num(v) || v == "px" || v == "auto" || a.is_some(),
            Val::Inset => is_num(v) || is_fraction(v) || matches!(v, "px" | "auto" | "full") || a.is_some(),
            Val::Size => is_num(v) || is_fraction(v) || SIZE_KEYS.contains(&v) || a.is_some(),
            Val::Color => is_color(v),
            Val::FontSize => {
                let size = v.split_once('/').map_or(v, |(s, _)| s);
                FONT_SIZES.contains(&size) || arb(size).is_some_and(arb_len)
            }
            Val::Keys(keys) => keys.contains(&v),
            Val::KeysNum(keys) => keys.contains(&v) || is_num(v) || a.is_some(),
            Val::Width => is_digits(v) || a.is_some_and(arb_len),
            Val::Shadow => {
                matches!(v, "sm" | "md" | "lg" | "xl" | "2xl" | "inner" | "none") || a.is_some_and(|i| !arb_color(i))
            }
        }
    }
}


struct Entry {
    prefix: &'static str,
    val: Val,
    label: &'static str,
    atoms: &'static [&'static str],
    neg: bool,
    bare: bool,
}

const fn e(prefix: &'static str, val: Val, label: &'static str, atoms: &'static [&'static str]) -> Entry {
    Entry { prefix, val, label, atoms, neg: false, bare: false }
}
const fn neg(prefix: &'static str, val: Val, label: &'static str, atoms: &'static [&'static str]) -> Entry {
    Entry { prefix, val, label, atoms, neg: true, bare: false }
}
const fn bare(prefix: &'static str, val: Val, label: &'static str, atoms: &'static [&'static str]) -> Entry {
    Entry { prefix, val, label, atoms, neg: false, bare: true }
}

const PL: &str = "padding-left";
const PR: &str = "padding-right";
const PT: &str = "padding-top";
const PB: &str = "padding-bottom";
const PS: &str = "padding-inline-start";
const PE: &str = "padding-inline-end";
const ML: &str = "margin-left";
const MR: &str = "margin-right";
const MT: &str = "margin-top";
const MB: &str = "margin-bottom";
const MS: &str = "margin-inline-start";
const ME: &str = "margin-inline-end";
const RTL: &str = "border-top-left-radius";
const RTR: &str = "border-top-right-radius";
const RBR: &str = "border-bottom-right-radius";
const RBL: &str = "border-bottom-left-radius";
const BWL: &str = "border-left-width";
const BWR: &str = "border-right-width";
const BWT: &str = "border-top-width";
const BWB: &str = "border-bottom-width";
const BCL: &str = "border-left-color";
const BCR: &str = "border-right-color";
const BCT: &str = "border-top-color";
const BCB: &str = "border-bottom-color";

const OVERFLOW: &[&str] = &["auto", "hidden", "clip", "visible", "scroll"];
const ALIGN: &[&str] = &["start", "end", "center", "baseline", "stretch"];

static TABLE: &[Entry] = &[
    e("p", Val::Spacing, "padding", &[PL, PR, PT, PB, PS, PE]),
    e("px", Val::Spacing, "horizontal padding", &[PL, PR]),
    e("py", Val::Spacing, "vertical padding", &[PT, PB]),
    e("pt", Val::Spacing, PT, &[PT]),
    e("pr", Val::Spacing, PR, &[PR]),
    e("pb", Val::Spacing, PB, &[PB]),
    e("pl", Val::Spacing, PL, &[PL]),
    e("ps", Val::Spacing, PS, &[PS]),
    e("pe", Val::Spacing, PE, &[PE]),
    neg("m", Val::Margin, "margin", &[ML, MR, MT, MB, MS, ME]),
    neg("mx", Val::Margin, "horizontal margin", &[ML, MR]),
    neg("my", Val::Margin, "vertical margin", &[MT, MB]),
    neg("mt", Val::Margin, MT, &[MT]),
    neg("mr", Val::Margin, MR, &[MR]),
    neg("mb", Val::Margin, MB, &[MB]),
    neg("ml", Val::Margin, ML, &[ML]),
    neg("ms", Val::Margin, MS, &[MS]),
    neg("me", Val::Margin, ME, &[ME]),
    neg("space-x", Val::Spacing, "horizontal child spacing", &["space-x"]),
    neg("space-y", Val::Spacing, "vertical child spacing", &["space-y"]),
    e("gap", Val::Spacing, "gap", &["column-gap", "row-gap"]),
    e("gap-x", Val::Spacing, "column-gap", &["column-gap"]),
    e("gap-y", Val::Spacing, "row-gap", &["row-gap"]),
    e("w", Val::Size, "width", &["width"]),
    e("h", Val::Size, "height", &["height"]),
    e("size", Val::Size, "width and height", &["width", "height"]),
    e("min-w", Val::Size, "min-width", &["min-width"]),
    e("max-w", Val::Size, "max-width", &["max-width"]),
    e("min-h", Val::Size, "min-height", &["min-height"]),
    e("max-h", Val::Size, "max-height", &["max-height"]),
    e("text", Val::FontSize, "font size", &["font-size"]),
    e("text", Val::Color, "text colour", &["color"]),
    e("text", Val::Keys(&["left", "center", "right", "justify", "start", "end"]), "text alignment", &["text-align"]),
    e(
        "font",
        Val::Keys(&["thin", "extralight", "light", "normal", "medium", "semibold", "bold", "extrabold", "black"]),
        "font weight",
        &["font-weight"],
    ),
    e("font", Val::Keys(&["sans", "serif", "mono"]), "font family", &["font-family"]),
    e("leading", Val::KeysNum(&["none", "tight", "snug", "normal", "relaxed", "loose"]), "line height", &["line-height"]),
    Entry {
        neg: true,
        ..e(
            "tracking",
            Val::KeysNum(&["tighter", "tight", "normal", "wide", "wider", "widest"]),
            "letter spacing",
            &["letter-spacing"],
        )
    },
    e("bg", Val::Color, "background colour", &["background-color"]),
    e("border", Val::Color, "border colour", &[BCL, BCR, BCT, BCB]),
    e("border-x", Val::Color, "horizontal border colour", &[BCL, BCR]),
    e("border-y", Val::Color, "vertical border colour", &[BCT, BCB]),
    e("border-t", Val::Color, BCT, &[BCT]),
    e("border-r", Val::Color, BCR, &[BCR]),
    e("border-b", Val::Color, BCB, &[BCB]),
    e("border-l", Val::Color, BCL, &[BCL]),
    e("ring", Val::Color, "ring colour", &["ring-color"]),
    e("shadow", Val::Color, "shadow colour", &["shadow-color"]),
    bare("border", Val::Width, "border width", &[BWL, BWR, BWT, BWB]),
    bare("border-x", Val::Width, "horizontal border width", &[BWL, BWR]),
    bare("border-y", Val::Width, "vertical border width", &[BWT, BWB]),
    bare("border-t", Val::Width, BWT, &[BWT]),
    bare("border-r", Val::Width, BWR, &[BWR]),
    bare("border-b", Val::Width, BWB, &[BWB]),
    bare("border-l", Val::Width, BWL, &[BWL]),
    e("border", Val::Keys(&["solid", "dashed", "dotted", "double", "hidden", "none"]), "border style", &["border-style"]),
    bare("ring", Val::Width, "ring width", &["ring-width"]),
    bare("rounded", Val::KeysNum(RADII), "border radius", &[RTL, RTR, RBR, RBL]),
    bare("rounded-t", Val::KeysNum(RADII), "top border radius", &[RTL, RTR]),
    bare("rounded-r", Val::KeysNum(RADII), "right border radius", &[RTR, RBR]),
    bare("rounded-b", Val::KeysNum(RADII), "bottom border radius", &[RBR, RBL]),
    bare("rounded-l", Val::KeysNum(RADII), "left border radius", &[RTL, RBL]),
    bare("rounded-tl", Val::KeysNum(RADII), RTL, &[RTL]),
    bare("rounded-tr", Val::KeysNum(RADII), RTR, &[RTR]),
    bare("rounded-br", Val::KeysNum(RADII), RBR, &[RBR]),
    bare("rounded-bl", Val::KeysNum(RADII), RBL, &[RBL]),
    bare("shadow", Val::Shadow, "box shadow", &["box-shadow"]),
    e("opacity", Val::KeysNum(&[]), "opacity", &["opacity"]),
    neg("inset", Val::Inset, "inset", &["left", "right", "top", "bottom", "inset-inline-start", "inset-inline-end"]),
    neg("inset-x", Val::Inset, "horizontal inset", &["left", "right"]),
    neg("inset-y", Val::Inset, "vertical inset", &["top", "bottom"]),
    neg("top", Val::Inset, "top", &["top"]),
    neg("right", Val::Inset, "right", &["right"]),
    neg("bottom", Val::Inset, "bottom", &["bottom"]),
    neg("left", Val::Inset, "left", &["left"]),
    neg("start", Val::Inset, "inset-inline-start", &["inset-inline-start"]),
    neg("end", Val::Inset, "inset-inline-end", &["inset-inline-end"]),
    neg("z", Val::KeysNum(&["auto"]), "z-index", &["z-index"]),
    e("overflow", Val::Keys(OVERFLOW), "overflow", &["overflow-x", "overflow-y"]),
    e("overflow-x", Val::Keys(OVERFLOW), "overflow-x", &["overflow-x"]),
    e("overflow-y", Val::Keys(OVERFLOW), "overflow-y", &["overflow-y"]),
    e("flex", Val::Keys(&["row", "row-reverse", "col", "col-reverse"]), "flex direction", &["flex-direction"]),
    e("flex", Val::Keys(&["wrap", "wrap-reverse", "nowrap"]), "flex wrap", &["flex-wrap"]),
    e(
        "justify",
        Val::Keys(&["normal", "start", "end", "center", "between", "around", "evenly", "stretch"]),
        "justify-content",
        &["justify-content"],
    ),
    e("justify-items", Val::Keys(&["start", "end", "center", "stretch", "normal"]), "justify-items", &["justify-items"]),
    e("justify-self", Val::Keys(&["auto", "start", "end", "center", "stretch"]), "justify-self", &["justify-self"]),
    e("items", Val::Keys(ALIGN), "align-items", &["align-items"]),
    e(
        "content",
        Val::Keys(&["normal", "center", "start", "end", "between", "around", "evenly", "baseline", "stretch"]),
        "align-content",
        &["align-content"],
    ),
    e("self", Val::Keys(&["auto", "start", "end", "center", "stretch", "baseline"]), "align-self", &["align-self"]),
    e("grid-cols", Val::KeysNum(&["none", "subgrid"]), "grid columns", &["grid-template-columns"]),
    e("grid-rows", Val::KeysNum(&["none", "subgrid"]), "grid rows", &["grid-template-rows"]),
    e("col-span", Val::KeysNum(&["full"]), "column span", &["grid-column"]),
    e("row-span", Val::KeysNum(&["full"]), "row span", &["grid-row"]),
    neg("order", Val::KeysNum(&["first", "last", "none"]), "order", &["order"]),
];

static KEYWORDS: &[(&[&str], &str, &[&str])] = &[
    (
        &[
            "block", "inline-block", "inline", "flex", "inline-flex", "grid", "inline-grid", "hidden", "table",
            "inline-table", "table-row", "table-cell", "contents", "flow-root", "list-item",
        ],
        "display",
        &["display"],
    ),
    (&["static", "fixed", "absolute", "relative", "sticky"], "position", &["position"]),
];

fn lookup(base: &str, negative: bool) -> Option<(&'static str, &'static [&'static str])> {
    if !negative {
        for (names, label, atoms) in KEYWORDS {
            if names.contains(&base) {
                return Some((label, atoms));
            }
        }
    }
    TABLE.iter().find_map(|en| {
        if negative && !en.neg {
            return None;
        }
        let rest = base.strip_prefix(en.prefix)?;
        let ok = if rest.is_empty() {
            en.bare && !negative
        } else {
            rest.strip_prefix('-').is_some_and(|v| en.val.accepts(v))
        };
        ok.then_some((en.label, en.atoms))
    })
}


fn split_variants(token: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in token.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth -= 1,
            ':' if depth == 0 => {
                parts.push(&token[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&token[start..]);
    parts
}

pub fn parse<'t>(token: &'t str, prefix: &str) -> Option<Utility<'t>> {
    let mut parts = split_variants(token);
    let mut base = parts.pop()?;
    if let Some(p) = prefix.strip_suffix(':').filter(|p| !p.is_empty()) {
        if parts.first() != Some(&p) {
            return None;
        }
        parts.remove(0);
    }
    if base.is_empty() || parts.iter().any(|v| v.is_empty()) {
        return None;
    }
    let mut important = false;
    if let Some(b) = base.strip_prefix('!') {
        important = true;
        base = b;
    } else if let Some(b) = base.strip_suffix('!') {
        important = true;
        base = b;
    }
    let mut negative = false;
    if !prefix.is_empty() && !prefix.ends_with(':') {
        if let Some(b) = base.strip_prefix('-').and_then(|b| b.strip_prefix(prefix)) {
            negative = true;
            base = b;
        } else {
            base = base.strip_prefix(prefix)?;
            if let Some(b) = base.strip_prefix('-') {
                negative = true;
                base = b;
            }
        }
    } else if let Some(b) = base.strip_prefix('-') {
        negative = true;
        base = b;
    }
    if base.is_empty() {
        return None;
    }
    let (label, atoms) = if let Some(inner) = arb(base) {
        let (prop, value) = inner.split_once(':')?;
        let prop = prop.trim().to_ascii_lowercase();
        let valid = !prop.is_empty() && prop.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        if negative || !valid || value.trim().is_empty() {
            return None;
        }
        (prop.clone(), vec![format!("[{prop}]")])
    } else {
        let (label, atoms) = lookup(base, negative)?;
        (label.to_string(), atoms.iter().map(|a| a.to_string()).collect())
    };
    parts.sort_unstable();
    parts.dedup();
    Some(Utility { token, variants: parts, important, label, atoms })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(t: &str) -> Utility<'_> {
        parse(t, "").unwrap_or_else(|| panic!("{t} should be a known utility"))
    }

    fn rel(a: &str, b: &str) -> Overlap {
        rel_p(a, b, "")
    }

    fn rel_p(a: &str, b: &str, prefix: &str) -> Overlap {
        match (parse(a, prefix), parse(b, prefix)) {
            (Some(x), Some(y)) => x.overlap(&y),
            _ => Overlap::None,
        }
    }

    #[test]
    fn conflicts_in_one_family() {
        for (a, b) in [
            ("p-2", "p-4"),
            ("text-red-500", "text-blue-600"),
            ("w-4", "w-[3px]"),
            ("md:p-2", "md:p-4"),
            ("hover:bg-red-500", "hover:bg-blue-500"),
            ("text-sm", "text-lg"),
            ("text-left", "text-center"),
            ("font-bold", "font-medium"),
            ("font-sans", "font-mono"),
            ("leading-6", "leading-tight"),
            ("tracking-wide", "tracking-[0.1em]"),
            ("border", "border-2"),
            ("border-red-500", "border-gray-200"),
            ("ring-2", "ring"),
            ("ring-red-500", "ring-blue-500/50"),
            ("rounded", "rounded-lg"),
            ("shadow", "shadow-lg"),
            ("opacity-50", "opacity-75"),
            ("block", "flex"),
            ("hidden", "inline-flex"),
            ("absolute", "relative"),
            ("top-0", "top-2"),
            ("z-10", "z-50"),
            ("overflow-hidden", "overflow-auto"),
            ("flex-row", "flex-col"),
            ("flex-wrap", "flex-nowrap"),
            ("justify-start", "justify-between"),
            ("items-center", "items-start"),
            ("content-center", "content-between"),
            ("self-start", "self-end"),
            ("grid-cols-2", "grid-cols-3"),
            ("col-span-2", "col-span-full"),
            ("order-1", "order-last"),
            ("gap-2", "gap-4"),
            ("space-x-2", "space-x-4"),
            ("min-h-screen", "min-h-0"),
            ("max-w-md", "max-w-[600px]"),
            ("size-4", "size-8"),
            ("bg-[#fff]", "bg-white"),
            ("text-[14px]", "text-base"),
            ("text-[#333]", "text-gray-500"),
            ("[color:red]", "[color:blue]"),
        ] {
            assert_eq!(rel(a, b), Overlap::Full, "{a} vs {b}");
        }
    }

    #[test]
    fn not_conflicts() {
        for (a, b) in [
            ("p-2", "md:p-4"),
            ("text-sm", "text-red-500"),
            ("text-sm", "text-center"),
            ("text-red-500", "text-left"),
            ("px-2", "py-4"),
            ("flex", "items-center"),
            ("items-center", "justify-between"),
            ("flex", "flex-col"),
            ("font-bold", "font-sans"),
            ("border", "border-red-500"),
            ("border-2", "border-dashed"),
            ("ring-2", "ring-blue-500"),
            ("shadow", "shadow-red-500"),
            ("bg-red-500", "text-red-500"),
            ("gap-x-2", "gap-y-4"),
            ("mt-2", "mb-2"),
            ("w-4", "h-4"),
            ("overflow-x-auto", "overflow-y-hidden"),
            ("[color:red]", "[background:red]"),
            ("hover:p-2", "focus:p-4"),
            ("!p-4", "p-2"),
            ("text-sm", "leading-6"),
        ] {
            assert_eq!(rel(a, b), Overlap::None, "{a} vs {b}");
        }
    }

    #[test]
    fn partial_overlaps_name_the_shared_sides() {
        let names = |a, b| match rel(a, b) {
            Overlap::Partial(v) => v,
            o => panic!("{a} vs {b}: {o:?}"),
        };
        assert_eq!(names("p-4", "px-2"), vec!["padding-left", "padding-right"]);
        assert_eq!(names("m-2", "mt-4"), vec!["margin-top"]);
        assert_eq!(names("inset-0", "top-2"), vec!["top"]);
        assert_eq!(names("rounded", "rounded-t-lg"), vec!["border-top-left-radius", "border-top-right-radius"]);
        assert_eq!(names("size-4", "w-2"), vec!["width"]);
        assert_eq!(names("gap-2", "gap-x-4"), vec!["column-gap"]);
        assert_eq!(names("overflow-hidden", "overflow-x-auto"), vec!["overflow-x"]);
        assert_eq!(names("border-2", "border-t-4"), vec!["border-top-width"]);
    }

    #[test]
    fn variants_are_an_unordered_set() {
        assert_eq!(rel("dark:md:hover:p-2", "hover:dark:md:p-4"), Overlap::Full);
        assert_eq!(rel("dark:md:p-2", "md:p-4"), Overlap::None);
        assert_eq!(u("md:hover:p-2").variants, vec!["hover", "md"]);
        assert_eq!(u("[&:hover]:p-2").variants, vec!["[&:hover]"]);
        assert_eq!(rel("[&:hover]:p-2", "[&:hover]:p-3"), Overlap::Full);
        assert_eq!(rel("supports-[display:grid]:grid", "supports-[display:grid]:flex"), Overlap::Full);
    }

    #[test]
    fn important_negative_and_arbitrary() {
        assert!(u("!p-4").important && u("p-4!").important && !u("p-4").important);
        assert_eq!(rel("!p-4", "!p-2"), Overlap::Full);
        assert_eq!(rel("p-4!", "!p-2"), Overlap::Full);
        assert_eq!(rel("-mt-2", "mt-4"), Overlap::Full);
        assert_eq!(rel("-top-1", "top-2"), Overlap::Full);
        assert_eq!(rel("-z-10", "z-10"), Overlap::Full);
        assert!(parse("-p-2", "").is_none(), "padding cannot be negative");
        assert!(parse("-flex", "").is_none());
        assert_eq!(rel("p-[3px]", "p-2"), Overlap::Full);
        assert_eq!(rel("bg-[#fff]", "bg-[rgb(0,0,0)]"), Overlap::Full);
        assert!(parse("bg-[url(/a.png)]", "").is_none(), "background image is not a colour");
        assert_eq!(rel("border-[3px]", "border-2"), Overlap::Full);
        assert_eq!(rel("border-[#000]", "border-red-500"), Overlap::Full);
        assert_eq!(rel("border-[3px]", "border-[#000]"), Overlap::None);
        assert_eq!(rel("text-[length:2rem]", "text-sm"), Overlap::Full);
        assert_eq!(rel("text-[color:var(--c)]", "text-red-500"), Overlap::Full);
        assert!(parse("text-[var(--x)]", "").is_none(), "ambiguous arbitrary text value");
        assert_eq!(u("[color:red]").atoms, vec!["[color]"]);
        assert_eq!(u("[--gap:1px]").atoms, vec!["[--gap]"]);
        assert!(parse("[nonsense]", "").is_none());
        assert_eq!(rel("bg-red-500/50", "bg-blue-500"), Overlap::Full);
        assert_eq!(rel("w-1/2", "w-full"), Overlap::Full);
        assert_eq!(rel("leading-[1.4]", "leading-7"), Overlap::Full);
    }

    #[test]
    fn prefixes() {
        assert_eq!(rel_p("tw-p-2", "tw-p-4", "tw-"), Overlap::Full);
        assert_eq!(rel_p("md:tw-p-2", "md:tw-p-4", "tw-"), Overlap::Full);
        assert_eq!(rel_p("-tw-mt-2", "tw-mt-4", "tw-"), Overlap::Full);
        assert_eq!(rel_p("!tw-p-2", "!tw-p-4", "tw-"), Overlap::Full);
        assert!(parse("p-2", "tw-").is_none(), "unprefixed tokens are not Tailwind with a prefix");
        assert_eq!(rel_p("tw:p-2", "tw:p-4", "tw:"), Overlap::Full);
        assert_eq!(rel_p("tw:md:p-2", "tw:md:p-4", "tw:"), Overlap::Full);
        assert!(parse("md:p-2", "tw:").is_none());
    }

    #[test]
    fn unknown_and_custom_classes_are_ignored() {
        for t in [
            "card", "btn", "btn--large", "container", "p-card", "text-brand", "bg-hero", "w-sidebar", "shadow-card",
            "font-display", "rounded-pill", "text-ellipsis", "content-none", "flex-1", "border-collapse", "z-modal",
            "text-redish-500", "bg-red-501", "", ":", "md:", "!",
        ] {
            assert!(parse(t, "").is_none(), "{t} should be unknown");
        }
    }
}
