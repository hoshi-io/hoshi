use std::collections::{HashMap, HashSet};

use ego_tree::{NodeId, NodeRef};
use html5ever::{Attribute, LocalName, QualName, ns};
use scraper::node::Element;
use scraper::{ElementRef, Html, Node, Selector, StrTendril};

struct Doc {
    html: Html,
    handles: Vec<NodeId>,
    ids: HashMap<NodeId, u32>,
    order: Option<HashMap<NodeId, usize>>,
}

#[derive(Default)]
pub(crate) struct DomStore {
    docs: Vec<Doc>,
}

type DomResult<T> = Result<T, String>;

impl Doc {
    fn intern(&mut self, id: NodeId) -> u32 {
        if let Some(&h) = self.ids.get(&id) {
            return h;
        }
        let h = self.handles.len() as u32;
        self.handles.push(id);
        self.ids.insert(id, h);
        h
    }

    fn node(&self, h: u32) -> DomResult<NodeRef<'_, Node>> {
        self.handles
            .get(h as usize)
            .and_then(|id| self.html.tree.get(*id))
            .ok_or_else(|| format!("invalid node handle {h}"))
    }

    fn sort(&mut self, ids: &mut Vec<NodeId>) {
        let order = self.order.get_or_insert_with(|| {
            self.html.tree.root().descendants().enumerate().map(|(i, n)| (n.id(), i)).collect()
        });
        ids.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
        ids.dedup();
    }
}

impl DomStore {
    pub fn parse(&mut self, source: &str) -> u32 {
        let html = Html::parse_document(source);
        let root = html.tree.root().id();
        let mut doc = Doc { html, handles: Vec::new(), ids: HashMap::new(), order: None };
        doc.intern(root);
        self.docs.push(doc);
        (self.docs.len() - 1) as u32
    }

    fn doc(&mut self, d: u32) -> DomResult<&mut Doc> {
        self.docs.get_mut(d as usize).ok_or_else(|| format!("invalid document handle {d}"))
    }

    pub fn select(&mut self, d: u32, h: u32, selector: &str) -> DomResult<Vec<u32>> {
        let doc = self.doc(d)?;
        let ctx = doc.node(h)?;
        let mut ids = query(ctx, selector)?;
        doc.sort(&mut ids);
        Ok(ids.into_iter().map(|id| doc.intern(id)).collect())
    }

    pub fn is(&mut self, d: u32, h: u32, selector: &str) -> DomResult<bool> {
        let doc = self.doc(d)?;
        let node = doc.node(h)?;
        match ElementRef::wrap(node) {
            Some(el) => matches(el, selector),
            None => Ok(false),
        }
    }

    pub fn closest(&mut self, d: u32, h: u32, selector: &str) -> DomResult<Option<u32>> {
        let doc = self.doc(d)?;
        let mut cur = Some(doc.node(h)?);
        let mut found = None;
        while let Some(n) = cur {
            if let Some(el) = ElementRef::wrap(n)
                && matches(el, selector)?
            {
                found = Some(n.id());
                break;
            }
            cur = n.parent();
        }
        Ok(found.map(|id| doc.intern(id)))
    }

    pub fn get(&mut self, d: u32, h: u32, what: &str) -> DomResult<Option<String>> {
        let doc = self.doc(d)?;
        let node = doc.node(h)?;
        let el = ElementRef::wrap(node);
        Ok(match what {
            "text" => Some(text_of(node)),
            "own_text" => Some(
                node.children()
                    .filter_map(|c| c.value().as_text().map(|t| t.to_string()))
                    .collect::<String>()
                    .trim()
                    .to_string(),
            ),
            "html" => match (el, node.value()) {
                (Some(el), _) => Some(el.inner_html()),
                (None, Node::Document) => Some(doc.html.html()),
                (None, Node::Text(t)) => Some(escape_text(t)),
                _ => None,
            },
            "outer" => match (el, node.value()) {
                (Some(el), _) => Some(el.html()),
                (None, Node::Document) => Some(doc.html.html()),
                (None, Node::Text(t)) => Some(escape_text(t)),
                _ => None,
            },
            "tag" => Some(match node.value() {
                Node::Element(e) => e.name().to_string(),
                Node::Text(_) => "#text".into(),
                Node::Comment(_) => "#comment".into(),
                Node::Document | Node::Fragment => "#document".into(),
                _ => "#other".into(),
            }),
            "type" => Some(match node.value() {
                Node::Element(_) => "tag",
                Node::Text(_) => "text",
                Node::Comment(_) => "comment",
                Node::Document | Node::Fragment => "root",
                _ => "directive",
            }.into()),
            "attrs" => {
                let map: HashMap<&str, &str> = el.map(|e| e.value().attrs().collect()).unwrap_or_default();
                Some(serde_json::to_string(&map).unwrap_or_else(|_| "{}".into()))
            }
            _ => return Err(format!("unknown property {what}")),
        })
    }

    pub fn attr(&mut self, d: u32, h: u32, name: &str) -> DomResult<Option<String>> {
        let doc = self.doc(d)?;
        Ok(doc.node(h)?.value().as_element().and_then(|e| e.attr(name)).map(str::to_string))
    }

    /// parent, next, prev, children (elements), contents / next_node (any node), siblings
    pub fn nav(&mut self, d: u32, h: u32, what: &str) -> DomResult<Vec<u32>> {
        let doc = self.doc(d)?;
        let node = doc.node(h)?;
        let is_el = |n: &NodeRef<Node>| n.value().is_element();
        let ids: Vec<NodeId> = match what {
            "parent" => node.parent().filter(is_el).map(|n| n.id()).into_iter().collect(),
            "next" => node.next_siblings().find(is_el).map(|n| n.id()).into_iter().collect(),
            "next_node" => node.next_sibling().map(|n| n.id()).into_iter().collect(),
            "prev" => node.prev_siblings().find(is_el).map(|n| n.id()).into_iter().collect(),
            "next_all" => node.next_siblings().filter(is_el).map(|n| n.id()).collect(),
            "prev_all" => {
                let mut v: Vec<NodeId> = node.prev_siblings().filter(is_el).map(|n| n.id()).collect();
                v.reverse();
                v
            }
            "children" => node.children().filter(is_el).map(|n| n.id()).collect(),
            "contents" => node.children().map(|n| n.id()).collect(),
            "siblings" => node
                .parent()
                .map(|p| p.children().filter(|c| is_el(c) && c.id() != node.id()).map(|c| c.id()).collect())
                .unwrap_or_default(),
            _ => return Err(format!("unknown direction {what}")),
        };
        Ok(ids.into_iter().map(|id| doc.intern(id)).collect())
    }

    pub fn sort(&mut self, d: u32, handles: &[u32]) -> DomResult<Vec<u32>> {
        let doc = self.doc(d)?;
        let mut ids: Vec<NodeId> = handles.iter().filter_map(|h| doc.handles.get(*h as usize).copied()).collect();
        doc.sort(&mut ids);
        Ok(ids.into_iter().map(|id| doc.intern(id)).collect())
    }

    /// remove, unwrap, empty, set_attr, remove_attr, and inserting parsed HTML:
    /// before, after, prepend, append, replace, set_html, set_text
    pub fn edit(&mut self, d: u32, h: u32, op: &str, a: &str, b: &str) -> DomResult<()> {
        let doc = self.doc(d)?;
        let id = doc.node(h)?.id();
        doc.order = None;
        let tree = &mut doc.html.tree;
        match op {
            "remove" => tree.get_mut(id).unwrap().detach(),
            "unwrap" => {
                let children: Vec<NodeId> = tree.get(id).unwrap().children().map(|c| c.id()).collect();
                let mut node = tree.get_mut(id).unwrap();
                for c in children {
                    node.insert_id_before(c);
                }
                node.detach();
            }
            "empty" => detach_children(tree, id),
            "set_attr" | "remove_attr" => {
                let mut node = tree.get_mut(id).unwrap();
                let Node::Element(el) = node.value() else { return Ok(()) };
                let mut attrs: Vec<Attribute> = el
                    .attrs
                    .iter()
                    .filter(|(k, _)| &*k.local != a)
                    .map(|(k, v)| Attribute { name: k.clone(), value: v.clone() })
                    .collect();
                if op == "set_attr" {
                    attrs.push(Attribute {
                        name: QualName::new(None, ns!(), LocalName::from(a)),
                        value: StrTendril::from(b),
                    });
                }
                // rebuilt rather than patched so the cached id/class lookups stay right
                *el = Element::new(el.name.clone(), attrs);
            }
            "set_text" => {
                detach_children(tree, id);
                tree.get_mut(id).unwrap().append(Node::Text(scraper::node::Text { text: StrTendril::from(a) }));
            }
            "before" | "after" | "prepend" | "append" | "replace" | "set_html" => {
                let fragment = Html::parse_fragment(a);
                let new_root = tree.extend_tree(fragment.tree).id();
                // a parsed fragment is <root><html>…nodes…</html></root>
                let holder = tree
                    .get(new_root)
                    .unwrap()
                    .children()
                    .find(|c| c.value().as_element().is_some_and(|e| e.name() == "html"))
                    .map(|c| c.id())
                    .unwrap_or(new_root);
                let nodes: Vec<NodeId> = tree.get(holder).unwrap().children().map(|c| c.id()).collect();
                if op == "set_html" {
                    detach_children(tree, id);
                }
                let mut target = tree.get_mut(id).unwrap();
                match op {
                    "before" | "replace" => nodes.iter().for_each(|n| { target.insert_id_before(*n); }),
                    "after" => nodes.iter().rev().for_each(|n| { target.insert_id_after(*n); }),
                    "prepend" => nodes.iter().rev().for_each(|n| { target.prepend_id(*n); }),
                    _ => nodes.iter().for_each(|n| { target.append_id(*n); }),
                }
                if op == "replace" {
                    target.detach();
                }
            }
            _ => return Err(format!("unknown edit {op}")),
        }
        Ok(())
    }
}

fn detach_children(tree: &mut ego_tree::Tree<Node>, id: NodeId) {
    let children: Vec<NodeId> = tree.get(id).unwrap().children().map(|c| c.id()).collect();
    for c in children {
        tree.get_mut(c).unwrap().detach();
    }
}

fn escape_text(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ─── Text ────────────────────────────────────────────────────────────────────

const BLOCK_TAGS: &[&str] = &[
    "address", "article", "aside", "blockquote", "dd", "div", "dl", "dt", "figcaption", "figure",
    "footer", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hr", "li", "main", "nav", "ol", "p",
    "pre", "section", "table", "tbody", "thead", "tfoot", "tr", "ul",
];

/// Text content with line breaks for <br> and block boundaries (and a space between table
/// cells), added only where the source has no whitespace already.
fn text_of(node: NodeRef<Node>) -> String {
    let mut out = String::new();
    let mut pending: Option<char> = None;
    for edge in node.traverse() {
        match edge {
            ego_tree::iter::Edge::Open(n) => match n.value() {
                Node::Text(t) => {
                    if let Some(sep) = pending.take()
                        && !out.is_empty()
                        && !out.ends_with(char::is_whitespace)
                        && !t.starts_with(char::is_whitespace)
                    {
                        out.push(sep);
                    }
                    out.push_str(t);
                }
                Node::Element(e) => match e.name() {
                    "br" => {
                        out.push('\n');
                        pending = None;
                    }
                    "td" | "th" => pending = pending.or(Some(' ')),
                    name if BLOCK_TAGS.contains(&name) => pending = Some('\n'),
                    _ => {}
                },
                _ => {}
            },
            ego_tree::iter::Edge::Close(n) => {
                if let Node::Element(e) = n.value() {
                    if BLOCK_TAGS.contains(&e.name()) {
                        pending = Some('\n');
                    } else if matches!(e.name(), "td" | "th") {
                        pending = pending.or(Some(' '));
                    }
                }
            }
        }
    }
    out
}

// Standard CSS goes to scraper as a whole. Only groups using jQuery's :contains() /
// :containsData() run through the step engine below.
#[derive(Clone, Copy, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

enum Filter {
    Contains(String),
    ContainsData(String),
    Has(String),
    Not(String),
}

struct Step {
    combinator: Combinator,
    base: Option<Selector>,
    filters: Vec<Filter>,
}

fn is_custom(sel: &str) -> bool {
    sel.contains(":contains")
}

/// Splits at top-level occurrences of `at`, ignoring anything inside quotes, [] or ().
fn split_top(s: &str, at: impl Fn(char) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut depth, mut quote, mut start) = (0i32, None::<char>, 0usize);
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), '\\') => { chars.next(); }
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '\\') => { chars.next(); }
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, _) if depth == 0 && at(c) => {
                out.push((start, i));
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push((start, s.len()));
    out
}

fn groups(sel: &str) -> Vec<&str> {
    split_top(sel, |c| c == ',').into_iter().map(|(a, b)| sel[a..b].trim()).filter(|g| !g.is_empty()).collect()
}

fn parse_selector(sel: &str) -> DomResult<Selector> {
    Selector::parse(sel).map_err(|e| format!("invalid selector `{sel}`: {e:?}"))
}

/// A group starting with a combinator ("> p") is relative to the context element.
fn scoped(group: &str) -> String {
    if group.starts_with(['>', '+', '~']) { format!(":scope {group}") } else { group.to_string() }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let b = s.as_bytes();
    if s.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[0] == b[s.len() - 1] {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn parse_steps(group: &str) -> DomResult<Vec<Step>> {
    let mut steps = Vec::new();
    let mut prev_end = 0;
    for (a, b) in split_top(group, |c| c.is_whitespace() || matches!(c, '>' | '+' | '~')) {
        let compound = group[a..b].trim();
        if compound.is_empty() {
            continue;
        }
        // everything between the previous compound and this one, separators included
        let sep = &group[prev_end..a];
        let combinator = if sep.contains('>') {
            Combinator::Child
        } else if sep.contains('+') {
            Combinator::Adjacent
        } else if sep.contains('~') {
            Combinator::Sibling
        } else {
            Combinator::Descendant
        };
        steps.push(parse_compound(combinator, compound)?);
        prev_end = b;
    }
    Ok(steps)
}

fn parse_compound(combinator: Combinator, compound: &str) -> DomResult<Step> {
    let mut base = String::new();
    let mut filters = Vec::new();
    let mut rest = compound;
    while let Some(i) = find_pseudo(rest) {
        base.push_str(&rest[..i]);
        let tail = &rest[i..];
        let (name, open) = [":containsData(", ":contains(", ":has(", ":not("]
            .iter()
            .find(|p| tail.starts_with(**p))
            .map(|p| (&p[1..p.len() - 1], p.len()))
            .unwrap();
        let close = matching_paren(tail, open - 1).ok_or_else(|| format!("unclosed :{name}( in `{compound}`"))?;
        let arg = &tail[open..close];
        let custom_arg = matches!(name, "has" | "not") && is_custom(arg);
        match name {
            "contains" => filters.push(Filter::Contains(unquote(arg))),
            "containsData" => filters.push(Filter::ContainsData(unquote(arg))),
            "has" if custom_arg => filters.push(Filter::Has(arg.to_string())),
            "not" if custom_arg => filters.push(Filter::Not(arg.to_string())),
            _ => base.push_str(&tail[..=close]),
        }
        rest = &tail[close + 1..];
    }
    base.push_str(rest);
    let base = base.trim();
    let base = if base.is_empty() { None } else { Some(parse_selector(base)?) };
    Ok(Step { combinator, base, filters })
}

/// Next top-level `:contains(`, `:containsData(`, `:has(` or `:not(` (the last two only
/// matter when their argument uses :contains, otherwise scraper handles them).
fn find_pseudo(s: &str) -> Option<usize> {
    let mut quote = None;
    let mut bracket = 0;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => bracket += 1,
            (None, ']') => bracket -= 1,
            (None, ':') if bracket == 0 => {
                let t = &s[i..];
                if t.starts_with(":contains(") || t.starts_with(":containsData(") {
                    return Some(i);
                }
                if (t.starts_with(":has(") || t.starts_with(":not(")) && is_custom(t) {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn matching_paren(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    for (i, c) in s[open..].char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn descendants<'a>(ctx: NodeRef<'a, Node>) -> impl Iterator<Item = ElementRef<'a>> {
    ctx.descendants().skip(1).filter_map(ElementRef::wrap)
}

/// Elements under `ctx` matching `selector`, in document order for plain CSS.
fn query(ctx: NodeRef<Node>, selector: &str) -> DomResult<Vec<NodeId>> {
    let scope = ElementRef::wrap(ctx);
    let groups = groups(selector);
    if groups.is_empty() {
        return Err(format!("empty selector `{selector}`"));
    }
    if !groups.iter().any(|g| is_custom(g)) {
        let css = groups.iter().map(|g| scoped(g)).collect::<Vec<_>>().join(", ");
        let sel = parse_selector(&css)?;
        return Ok(descendants(ctx).filter(|e| sel.matches_with_scope(e, scope)).map(|e| e.id()).collect());
    }
    let mut out = Vec::new();
    for g in groups {
        if is_custom(g) {
            out.extend(run_steps(ctx, &parse_steps(g)?)?);
        } else {
            let sel = parse_selector(&scoped(g))?;
            out.extend(descendants(ctx).filter(|e| sel.matches_with_scope(e, scope)).map(|e| e.id()));
        }
    }
    Ok(out)
}

fn run_steps(ctx: NodeRef<Node>, steps: &[Step]) -> DomResult<Vec<NodeId>> {
    let scope = ElementRef::wrap(ctx);
    let mut current: Vec<NodeRef<Node>> = vec![ctx];
    for step in steps {
        let mut next = Vec::new();
        let mut seen = HashSet::new();
        for node in &current {
            let candidates: Box<dyn Iterator<Item = NodeRef<Node>>> = match step.combinator {
                Combinator::Descendant => Box::new(node.descendants().skip(1)),
                Combinator::Child => Box::new(node.children()),
                Combinator::Adjacent => Box::new(node.next_siblings().filter(|n| n.value().is_element()).take(1)),
                Combinator::Sibling => Box::new(node.next_siblings()),
            };
            for cand in candidates {
                let Some(el) = ElementRef::wrap(cand) else { continue };
                if step.base.as_ref().is_some_and(|s| !s.matches_with_scope(&el, scope)) {
                    continue;
                }
                if passes(el, &step.filters)? && seen.insert(cand.id()) {
                    next.push(cand);
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    Ok(current.into_iter().map(|n| n.id()).collect())
}

fn passes(el: ElementRef, filters: &[Filter]) -> DomResult<bool> {
    for f in filters {
        let ok = match f {
            Filter::Contains(t) => el.text().collect::<String>().contains(t.as_str()),
            Filter::ContainsData(t) => el
                .children()
                .filter_map(|c| c.value().as_text().map(|x| x.to_string()))
                .collect::<String>()
                .contains(t.as_str()),
            Filter::Has(sel) => !query(*el, sel)?.is_empty(),
            Filter::Not(sel) => !matches(el, sel)?,
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

fn matches(el: ElementRef, selector: &str) -> DomResult<bool> {
    if !is_custom(selector) {
        return Ok(parse_selector(selector)?.matches(&el));
    }
    // :contains needs the step engine: run the selector from the root and look for el
    let root = el.tree().root();
    Ok(query(root, selector)?.contains(&el.id()))
}
