//! Parser entry point.
//!
//! One pass over the bytes builds the tree directly; there is no token stream.

use memchr::{memchr, memmem};

use oxc_allocator::{Allocator, ArenaVec};

use crate::{
    ast::*,
    diagnostic::{Diagnostic, DiagnosticKind},
    span::{Span, span},
};

pub struct Parser<'a> {
    allocator: &'a Allocator,
    source: &'a str,
}

impl<'a> Parser<'a> {
    pub fn new(allocator: &'a Allocator, source: &'a str) -> Self {
        Self { allocator, source }
    }

    /// Front matter is not handled here: callers strip it before parsing.
    ///
    /// # Errors
    ///
    /// The first broken structure (see [`DiagnosticKind`]); there is no recovery.
    pub fn parse(self) -> Result<Root<'a>, Diagnostic> {
        if u32::try_from(self.source.len()).is_err() {
            return Err(Diagnostic::new(DiagnosticKind::SourceTooLong, Span::empty(0)));
        }
        // About one node per 16 bytes: the median of 994 real-world HTML and Angular templates (vscode, mdn-content, ecosystem-ci).
        // Vue SFCs are sparser (a `<script>` is one text node); reserving too much costs less than growing in the arena.
        let mut nodes = ArenaVec::with_capacity_in(self.source.len() / 16 + 1, &self.allocator);
        nodes.push(Node {
            kind: NodeKind::Document,
            span: span(0, self.source.len()),
            parent: None,
            next: None,
            first_child: None,
            last_child: None,
        });
        loop {
            let mut builder = Builder::new(self.allocator, self.source, nodes);
            match builder.run() {
                Ok(()) => return Ok(Root { nodes: builder.nodes }),
                Err(diagnostic) => return Err(diagnostic),
            }
        }
    }
}

/// What the content at the bottom of the stack inherits
#[derive(Clone, Copy)]
struct Context {
    v_pre: bool,
    /// Inside an Angular ICU case: `}` closes it, and blocks and `@let` do not start.
    icu: bool,
    /// Angular: in the HTML namespace under a prefix that names none (`<x:g>`, `<html:p>`),
    /// which its compiler gives the descendants too (`:x:p`): the tag table applies to no name.
    prefixed: bool,
    /// Angular: under an element with `ngNonBindable`, which its compiler reads as its `NonBindableVisitor` does:
    /// blocks, `@let` and `{{ }}` as text, attributes as plain ones.
    non_bindable: bool,
}

impl Context {
    const ROOT: Self = Self { v_pre: false, icu: false, prefixed: false, non_bindable: false };
}

enum Stop {
    Error(Diagnostic),
    /// A Vue file turned out to be an HTML page; parse again with HTML rules.
    Html,
}

type PResult<T> = Result<T, Diagnostic>;

fn error<T>(kind: DiagnosticKind, span: Span) -> PResult<T> {
    Err(Diagnostic::new(kind, span))
}

/// Where a tag name ends, as in the HTML tokenizer: quotes, `<` and `=` are part of it.
fn is_tag_name_end(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'>' | b'/')
}

/// Where an attribute name ends, past its first character and whitespace: as a tag name, at `=`, or at a quote (an error then).
fn ends_attribute_name(b: u8) -> bool {
    matches!(b, b'>' | b'/' | b'=' | b'"' | b'\'')
}

impl Builder<'_> {
    /// `[from, to)` without ASCII whitespace at its edges; empty at `to` for whitespace only.
    fn trimmed(&self, from: usize, to: usize) -> Span {
        let (lead, trail) = trim(&self.bytes[from..to]);
        span(from + lead, from + lead.max(trail))
    }
}

/// JS's `\s` and `trim()`: Unicode's White_Space without U+0085, and U+FEFF.
fn is_js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// Past the JS whitespace at `from`.
fn skip_js_space(s: &str, from: usize) -> usize {
    s.len() - s[from..].trim_start_matches(is_js_space).len()
}

/// `range` of `s` without JS whitespace at its edges.
fn trim_js(s: &str, (start, end): (usize, usize)) -> (usize, usize) {
    let part = &s[start..end];
    let lead = part.len() - part.trim_start_matches(is_js_space).len();
    let trail = part.trim_end_matches(is_js_space).len();
    (start + lead, start + lead.max(trail))
}

/// A letter, digit, `_` or `$`: what an Angular expression's identifier holds.
fn is_identifier_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$')
}

/// `<` followed by a letter, `/`, `!` or `?` at `at`: a tag, a comment, a declaration or a processing instruction starts
/// (Angular's `_isTagStart`).
fn is_tag_start(bytes: &[u8], at: usize) -> bool {
    bytes[at] == b'<'
        && bytes
            .get(at + 1)
            .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'))
}

/// Where the leading ASCII whitespace of `bytes` ends and the trailing one starts.
/// For whitespace-only input they cross (`(len, 0)`): the content is `lead..lead.max(trail)`.
fn trim(bytes: &[u8]) -> (usize, usize) {
    (bytes.len() - bytes.trim_ascii_start().len(), bytes.trim_ascii_end().len())
}

/// An element (or an Angular block or ICU) whose end has not been seen yet.
/// What a `}` closes ([`Open::braced`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Braced {
    /// An element, closed by its end tag.
    No,
    /// A block, an ICU expression or one of its cases, the node at [`Open::id`].
    Node,
    /// A block under `ngNonBindable`, read as text from the offset: no node of its own, [`Open::id`] its parent.
    Text(usize),
}

struct Open<'a> {
    id: NodeId,
    /// The tag name as written, for matching end tags; empty for a braced one.
    name: &'a str,
    /// What `}` closes, and no end tag: a block, an ICU expression or one of its cases.
    braced: Braced,
    // tag: Tag,
    /// The element may go without an end tag when its parent's closes it
    /// (closed by its parent, or a `/>` HTML ignored: `<my-el />`, closed as in browsers).
    omittable: bool,
    /// The nearest entry at or below this one that implicit closing (`start_tag`) checks:
    /// with `whatwg`, it passes an omittable one no start tag closes (`<my-el />`).
    look: Option<usize>,
    /// What the element's children inherit.
    context: Context,
}

struct Builder<'a> {
    allocator: &'a Allocator,
    source: &'a str,
    /// The source up to where the current parse stops.
    bytes: &'a [u8],
    /// What the bottom of the stack inherits, and where its nodes go.
    base: Context,
    base_parent: NodeId,
    pos: usize,
    stack: Vec<Open<'a>>,
    nodes: ArenaVec<'a, Node<'a>>,
}

impl<'a> Builder<'a> {
    /// `nodes` holds the document node.
    fn new(allocator: &'a Allocator, source: &'a str, nodes: ArenaVec<'a, Node<'a>>) -> Self {
        Self {
            allocator,
            source,
            bytes: source.as_bytes(),
            base: Context::ROOT,
            base_parent: NodeId::DOCUMENT,
            pos: 0,
            stack: vec![],
            nodes,
        }
    }

    fn run(&mut self) -> PResult<()> {
        while self.pos < self.bytes.len() {
            // The text stops at markup, or at the end
            if !self.at_markup(self.pos) {
                // self.text(self.bytes.len(), true)?;
                if self.pos == self.bytes.len() {
                    break;
                }
            }
            // self.markup()?;
        }
        while let Some(open) = self.stack.pop() {
            self.close(&open, None, self.bytes.len());
            continue;
        }
        Ok(())
    }

    /// Parses `[start, end)` as the children of `parent`, from scratch, with what the current position inherits.
    /// Returns whether it parsed; if not, nothing was added.
    fn parse_within(&mut self, parent: NodeId, start: usize, end: usize) -> bool {
        let len = self.nodes.len();
        let mut sub = Builder {
            allocator: self.allocator,
            source: self.source,
            bytes: &self.source.as_bytes()[..end],
            base: self.context(),
            base_parent: parent,
            pos: start,
            stack: vec![],
            nodes: std::mem::replace(&mut self.nodes, ArenaVec::new_in(&self.allocator)),
        };
        let parsed = sub.run().is_ok();
        self.nodes = sub.nodes;
        if !parsed {
            self.nodes.truncate(len);
            let parent = &mut self.nodes[parent.index()];
            parent.first_child = None;
            parent.last_child = None;
        }
        parsed
    }

    // --- Scanning helpers
    // The hot ones inline, with their dialect-only paths split out and the dialect checks of `at_markup` kept out of line:
    // grown by those, they stop inlining

    fn byte(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    /// The first offset from `at` whose byte fails `pred`.
    fn skip(&self, at: usize, mut pred: impl FnMut(u8) -> bool) -> usize {
        self.bytes[at..].iter().position(|&b| !pred(b)).map_or(self.bytes.len(), |i| at + i)
    }

    /// The length of the whitespace at `at` in a tag or a block's head, 0 for none: ASCII whitespace, as in the HTML tokenizer;
    /// in Angular also VT, U+000E–U+001F and NBSP, as its compiler reads them (DIVERGENCES.md#whitespace-in-tags).
    fn ws_len(&self, at: usize) -> usize {
        match self.byte(at) {
            Some(b) if b.is_ascii_whitespace() => 1,
            _ => 0,
        }
    }

    #[inline]
    fn skip_ws(&self, at: usize) -> usize {
        self.skip(at, |b| b.is_ascii_whitespace())
    }

    /// The first offset from `at` that is whitespace or a byte `end` takes.
    #[inline]
    fn until_ws_or(&self, at: usize, end: impl Fn(u8) -> bool) -> usize {
        self.skip(at, |b| !b.is_ascii_whitespace() && !end(b))
    }

    #[inline]
    fn tag_name_end(&self, at: usize) -> usize {
        self.until_ws_or(at, |b| matches!(b, b'>' | b'/'))
    }

    /// Where an end tag's name starts after `</` at `start`:
    /// right there, as in the HTML tokenizer; past whitespace, as Vue's and Angular's compilers read it (DIVERGENCES.md#end-tag-after-whitespace).
    fn end_tag_name_start(&self, start: usize) -> usize {
        self.skip_ws(start + 2)
    }

    /// The offset of `pat` in `[from, limit)`.
    fn find(&self, from: usize, limit: usize, pat: &[u8]) -> Option<usize> {
        let haystack = &self.bytes[from..limit];
        match pat {
            [b] => memchr(*b, haystack),
            _ => memmem::find(haystack, pat),
        }
        .map(|i| from + i)
    }

    fn starts_with_ci(&self, at: usize, pat: &str) -> bool {
        self.bytes[at..].get(..pat.len()).is_some_and(|b| b.eq_ignore_ascii_case(pat.as_bytes()))
    }

    /// `<` followed by what can start markup; any other `<` is text.
    /// In a Vue SFC, a void element's end tag (`</br>`) is text too: Vue drops it (DIVERGENCES.md#void-element-end-tags).
    #[inline]
    fn at_markup(&self, at: usize) -> bool {
        is_tag_start(self.bytes, at)
    }

    /// What the current element's next child inherits.
    /// Where the next node goes.
    fn parent(&self) -> NodeId {
        self.stack.last().map_or(self.base_parent, |open| open.id)
    }

    fn context(&self) -> Context {
        self.stack.last().map_or(self.base, |open| open.context)
    }

    // --- Tree

    /// Appends a node as the last child of the current element.
    fn push(&mut self, kind: NodeKind<'a>, span: Span) -> NodeId {
        let parent = self.parent();
        let id = NodeId::from_index(self.nodes.len());
        let prev = self.nodes[parent.index()].last_child;
        self.nodes.push(Node {
            kind,
            span,
            parent: Some(parent),
            next: None,
            first_child: None,
            last_child: None,
        });
        match prev {
            Some(prev) => self.nodes[prev.index()].next = Some(id),
            None => self.nodes[parent.index()].first_child = Some(id),
        }
        self.nodes[parent.index()].last_child = Some(id);
        id
    }

    fn element_mut(&mut self, id: NodeId) -> &mut Element<'a> {
        match &mut self.nodes[id.index()].kind {
            NodeKind::Element(el) => el,
            _ => unreachable!("`id` is an element's"),
        }
    }

    /// `at` is where the element's content ends when it has no end tag.
    fn close(&mut self, open: &Open<'a>, end_tag: Option<EndTag>, at: usize) {
        self.element_mut(open.id).end_tag = end_tag;
        let node = &mut self.nodes[open.id.index()];
        let end = end_tag.map_or(at, |tag| tag.span.end as usize);
        node.span = span(node.span.start as usize, end);
    }

    /// Closes the open elements above the first `len` at `at`, when each is omittable;
    /// `false`, closing none, when one is not.
    fn close_omitted_above(&mut self, len: usize, at: usize) -> bool {
        let omittable = self.stack[len..].iter().all(|open| open.omittable);
        if omittable {
            self.close_down_to(len, at);
        }
        omittable
    }

    /// Closes the open elements from `stack[len]` up at `at`, without end tags.
    fn close_down_to(&mut self, len: usize, at: usize) {
        while self.stack.len() > len {
            let open = self.stack.pop().expect("len < stack.len()");
            self.close(&open, None, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors() {
        use DiagnosticKind::*;
        for (source, kind, at) in [
            ("<!-- a", UnterminatedComment, 0),
            ("<!x", UnterminatedComment, 0),
            ("<![CDATA[ a", UnterminatedCdata, 0),
            ("<!doctype html", UnterminatedDocType, 0),
            ("<div", UnterminatedStartTag, 0),
            ("</div", UnterminatedEndTag, 0),
            ("<div a /* c", UnterminatedStartTag, 0),
            // The comment runs past the `>`, to the end
            ("<div // c>x</div>", UnterminatedStartTag, 0),
            ("<a b='c>", UnterminatedAttributeValue, 5),
            ("<a / b>", UnexpectedCharacterInTag, 3),
            ("<a \"b\">", UnexpectedCharacterInTag, 3),
            ("<a b\"c=1>", UnexpectedCharacterInTag, 4),
            ("<a b=\"c(\"d\")\">", UnexpectedCharacterInTag, 10),
            ("</div>", UnexpectedEndTag, 0),
            ("<div><span></div>", UnexpectedEndTag, 11),
            ("a<//>", UnexpectedEndTag, 1),
            // An omitted element's end tag where WHATWG reads it with an error
            ("<div></body>", UnexpectedEndTag, 5),
            ("<p>x</p></head>", UnexpectedEndTag, 8),
            ("<body></body></body>", UnexpectedEndTag, 13),
            ("<html></html></body>", UnexpectedEndTag, 13),
            ("</html></body>", UnexpectedEndTag, 7),
            ("</head></head>", UnexpectedEndTag, 7),
        ] {
            let allocator = Allocator::default();
            let diagnostic = Parser::new(&allocator, source).parse().unwrap_err();
            assert_eq!((diagnostic.kind, diagnostic.span.start), (kind, at), "{source:?}");
            assert!(diagnostic.span.end as usize <= source.len(), "{source:?}");
        }
    }
}
