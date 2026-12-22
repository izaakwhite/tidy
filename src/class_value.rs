use crate::markup::match_brace;
use regex::Regex;
use std::sync::LazyLock;

const EXPRESSION: char = '\u{F8FF}';

static BRANCH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\{\{[~{]*[#^]|\b(if|unless|else|elsif|elseif|elif|case|when|switch|for|foreach|each|while|do|end\w*)\b",
    )
    .unwrap()
});
static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^@(if|else|elseif|end[a-z]+|unless|isset|empty|auth|guest|for|foreach|forelse|while|switch|case|default|break|php)(\W|$)",
    )
    .unwrap()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassValue {
    pub tokens: Vec<String>,
    pub dynamic: bool,
    pub branching: bool,
}

struct Masked {
    text: String,
    branching: bool,
}

pub fn parse(raw: &str) -> ClassValue {
    let Masked { text, mut branching } = mask_expressions(raw);
    let mut tokens = Vec::new();
    let mut dynamic = false;
    for token in text.split_whitespace() {
        let directive = DIRECTIVE.is_match(token);
        branching |= directive;
        if !directive && is_class_name(token) {
            tokens.push(token.to_string());
        } else {
            dynamic = true;
        }
    }
    ClassValue { tokens, dynamic, branching }
}

fn is_class_name(token: &str) -> bool {
    !token.contains([EXPRESSION, '$', '{', '}']) && token.contains(char::is_alphanumeric)
}

fn mask_expressions(raw: &str) -> Masked {
    let mut text = String::with_capacity(raw.len());
    let mut branching = false;
    let mut in_brackets = false;
    let mut i = 0;
    while let Some(ch) = raw[i..].chars().next() {
        let rest = &raw[i..];
        let quoted = matches!(ch, '"' | '\'' | '`') && !in_brackets;
        let len = if rest.starts_with("<%") {
            Some(length_through(rest, 2, "%>"))
        } else if rest.starts_with("<?") {
            Some(length_through(rest, 2, "?>"))
        } else if ch == '{' {
            Some(match_brace(rest, 0).map_or(rest.len(), |close| close + 1))
        } else if quoted {
            Some(length_through(rest, 1, &rest[..1]))
        } else {
            None
        };
        if let Some(len) = len {
            let expression = &rest[..len];
            branching |= BRANCH.is_match(expression) || (quoted && expression.contains('?'));
            text.push(EXPRESSION);
            i += len;
            continue;
        }
        match ch {
            '[' => in_brackets = true,
            ']' => in_brackets = false,
            c if c.is_whitespace() => in_brackets = false,
            _ => {}
        }
        text.push(ch);
        i += ch.len_utf8();
    }
    Masked { text, branching }
}

fn length_through(text: &str, from: usize, close: &str) -> usize {
    text[from..].find(close).map_or(text.len(), |p| from + p + close.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(raw: &str, tokens: &[&str], dynamic: bool, branching: bool) {
        let v = parse(raw);
        assert_eq!(v.tokens, tokens, "{raw}");
        assert_eq!((v.dynamic, v.branching), (dynamic, branching), "{raw}");
    }

    #[test]
    fn plain_and_tailwind_values_are_static() {
        check("btn  btn\n primary", &["btn", "btn", "primary"], false, false);
        let tw = "[&>p]:mt-4 content-['x'] w-[calc(100%+2px)] @container @md:p-2 !p-1 -mt-2 w-1/2";
        check(tw, &tw.split(' ').collect::<Vec<_>>(), false, false);
    }

    #[test]
    fn template_tags_are_not_classes() {
        check("btn <%= foo %> <%= bar %>", &["btn"], true, false);
        check("btn <?php echo a(); ?> <?= b() ?>", &["btn"], true, false);
        check("btn {{ a }} {{ a }} btn", &["btn", "btn"], true, false);
        check("btn-<%= a %> btn-<%= b %>", &[], true, false);
        check("a ${x ? 'b' : 'c'} a", &["a", "a"], true, false);
        check("btn <%= link(", &["btn"], true, false);
        check("btn $a $a", &["btn"], true, false);
    }

    #[test]
    fn string_concatenation_is_not_classes() {
        check("a ' + b + ' c ' + d + '", &["a", "c"], true, false);
        check("a '+b+' a '+b+'", &["a", "a"], true, false);
        check("a ' + (on ? 'p-2' : 'p-4') + '", &["a"], true, true);
        check("a \\\n b \\\n c", &["a", "b", "c"], true, false);
    }

    #[test]
    fn control_flow_is_branching() {
        for raw in [
            "{{#if x}} a {{else}} a b {{/if}}",
            "{{#active}} a {{/active}}",
            "{% if x %} a {% else %} a {% endif %}",
            "<% if x %> a <% else %> a <% end %>",
            "<?php if (x()): ?> a <?php else: ?> a <?php endif ?>",
            "@if(foo()) a @endif @if(bar()) a @endif",
        ] {
            let v = parse(raw);
            assert!(v.dynamic && v.branching, "{raw}");
        }
    }
}
