use comrak::nodes::{Node, NodeValue};
use comrak::{Anchorizer, Arena, Options, markdown_to_html, parse_document};
use std::path::Path;

const STYLE: &str = include_str!("style.css");

pub struct TocEntry {
    pub level: u8,
    pub slug: String,
    pub text: String,
}

fn options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.header_id_prefix = Some(String::new());
    o.extension.table = true;
    o.extension.strikethrough = true;
    o.extension.autolink = true;
    o
}

/// Collect h1-h3 headings with the same slugs the renderer will emit.
/// shortcut: explicit {#id} attributes would desync the anchor sequence;
/// upgrade if users report broken anchors on docs using them.
fn collect_toc(doc: &Node<'_>) -> Vec<TocEntry> {
    let mut anchorizer = Anchorizer::new();
    let mut out = Vec::new();
    for node in doc.descendants() {
        let level = match &node.data.borrow().value {
            NodeValue::Heading(h) if h.level <= 3 => h.level,
            _ => continue,
        };
        let text = node.collect_text();
        out.push(TocEntry {
            level,
            slug: anchorizer.anchorize(&text),
            text,
        });
    }
    out
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const PAGE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__</title>
<style>__STYLE__</style>
</head>
<body>
<div class="wrap">
__TOC__
<main>
<article>
__BODY__
</article>
</main>
</div>
</body>
</html>
"#;

/// Replace each `__TOKEN__` in `template` exactly once, in a single pass, so
/// inserted values can never be re-substituted (chained replace would inject
/// document content containing a token into the page).
fn fill(template: &str, parts: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('_') {
        let token = parts
            .iter()
            .find_map(|(t, _)| rest[start..].starts_with(t).then_some(*t));
        match token {
            Some(t) => {
                let value = parts.iter().find(|(p, _)| *p == t).unwrap().1;
                out.push_str(&rest[..start]);
                out.push_str(value);
                rest = &rest[start + t.len()..];
            }
            None => {
                out.push_str(&rest[..=start]);
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn page(markdown: &str, title: &str) -> String {
    let arena = Arena::new();
    let opts = options();
    let doc = parse_document(&arena, markdown, &opts);
    let toc = collect_toc(&doc);
    let body = markdown_to_html(markdown, &opts);

    let toc_html = if toc.is_empty() {
        String::new()
    } else {
        let mut s = String::from("<nav class=\"toc\"><h2>Contents</h2><ul>\n");
        for e in &toc {
            s += &format!(
                "<li class=\"l{}\"><a href=\"#{}\">{}</a></li>\n",
                e.level,
                e.slug,
                escape_html(&e.text)
            );
        }
        s.push_str("</ul></nav>");
        s
    };

    fill(
        PAGE,
        &[
            ("__TITLE__", &escape_html(title)),
            ("__STYLE__", STYLE),
            ("__TOC__", &toc_html),
            ("__BODY__", &body),
        ],
    )
}

/// Render the file at `path`; returns (html body, http status).
/// Unreadable files yield a valid error page instead of failing.
pub fn render_page(path: &Path) -> (String, u16) {
    match std::fs::read_to_string(path) {
        Ok(markdown) => {
            let title = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "mdview".to_string());
            (page(&markdown, &title), 200)
        }
        Err(e) => {
            // Detail goes to the server log, not to clients: the error text
            // contains the absolute file path.
            eprintln!("mdview: cannot read '{}': {e}", path.display());
            (error_page(), 500)
        }
    }
}

fn error_page() -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>mdview</title>\
         <style>{STYLE}</style></head><body><main><article>\
         <h1>File could not be read</h1>\
         </article></main></body></html>"
    )
}

pub fn not_found_page() -> String {
    "<!doctype html><html><head><meta charset=\"utf-8\"><title>mdview</title></head>\
     <body><main><article><h1>404</h1><p>mdview serves only the selected file.</p>\
     </article></main></body></html>"
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn headings_get_anchors_and_toc() {
        let html = page(
            "# Alpha\n\n## Beta\n\ntext\n\n### Gamma\n\n#### Delta\n",
            "t",
        );
        assert!(html.contains("<h1 id=\"alpha\">"), "{html}");
        assert!(html.contains("<h2 id=\"beta\">"));
        assert!(html.contains("<h3 id=\"gamma\">"));
        assert!(html.contains("<h4 id=\"delta\">Delta"), "h4 renders");
        assert!(html.contains("<nav class=\"toc\">"));
        assert!(html.contains("<a href=\"#alpha\">Alpha</a>"));
        assert!(html.contains("<a href=\"#beta\">Beta</a>"));
        assert!(html.contains("<a href=\"#gamma\">Gamma</a>"));
        assert!(!html.contains("Delta</a>"), "h4 excluded from ToC");
        assert!(html.contains("<style>"), "css embedded");
    }

    #[test]
    fn duplicate_headings_get_distinct_slugs() {
        let html = page("# Same\n\n# Same\n", "t");
        assert!(html.contains("<h1 id=\"same\">"));
        assert!(html.contains("<h1 id=\"same-1\">"));
        assert!(html.contains("href=\"#same-1\""));
    }

    #[test]
    fn no_headings_no_toc() {
        let html = page("just text\n", "t");
        assert!(!html.contains("<nav"));
        assert!(html.contains("just text"));
    }

    #[test]
    fn toc_text_is_escaped() {
        let html = page("# a < b & c\n", "t");
        assert!(html.contains("a &lt; b &amp; c</a>"), "{html}");
    }

    #[test]
    fn unreadable_file_yields_error_page() {
        let missing = PathBuf::from("/nonexistent/mdview-test/file.md");
        let (html, status) = render_page(&missing);
        assert_eq!(status, 500);
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("File could not be read"));
        assert!(!html.contains("/nonexistent"), "no path leak: {html}");
    }

    #[test]
    fn template_tokens_in_inserted_values_are_not_resubstituted() {
        // The title is inserted raw (not markdown-parsed). If substitution
        // re-scanned inserted values, the old chained-replace would splice the
        // whole body into <title> here. Single-pass fill must leave it literal.
        let html = page("# Real heading\n\nbody text\n", "__BODY__");
        assert!(html.contains("<title>__BODY__</title>"), "{html}");
        // Each structural piece appears exactly once: no double-injection.
        assert_eq!(html.matches("<nav class=\"toc\">").count(), 1);
        assert_eq!(html.matches("<article>").count(), 1);
        assert_eq!(html.matches("body text").count(), 1);
    }

    #[test]
    fn fill_replaces_each_token_once() {
        let out = fill("a__X__b__X__c", &[("__X__", "!")]);
        assert_eq!(out, "a!b!c");
        assert_eq!(fill("no tokens_", &[("__X__", "!")]), "no tokens_");
    }
}
