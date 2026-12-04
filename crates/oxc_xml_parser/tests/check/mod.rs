//! The AST invariants a formatter relies on, shared by `tests/ast.rs` and `tasks/sig` (the differential fuzz):
//! links are consistent (`next` chains end at `last_child`);
//! siblings are ordered and disjoint, inside their parent, and so are attributes inside the start tag;
//! an attribute holds its name, then its value; `kinds` is the kinds of the children;
//! the document holds, in order, an optional XML declaration (at offset 0), misc, at most one DOCTYPE, exactly one element, misc;
//! an XML declaration's attributes and a DOCTYPE's name, literals and internal subset are in the node, in order.

use oxc_xml_parser::{
    Span,
    ast::{ContentKinds, ExternalIdKind, Node, NodeId, NodeKind, Root},
};

/// The first broken invariant under `id`.
pub fn check(root: &Root<'_>, id: NodeId) -> Result<(), String> {
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        let parent = &root[id];
        let inner = match &parent.kind {
            NodeKind::Element(el) => {
                let tag = el.start_tag;
                if tag.start != parent.span.start || tag.end > parent.span.end {
                    return Err(format!("start tag {tag:?} in {:?}", parent.span));
                }
                let name = el.name;
                if !(tag.start < name.span.start
                    && name.span.start <= name.local_start
                    && name.local_start <= name.span.end
                    && name.span.end <= tag.end)
                {
                    return Err(format!("name {name:?} in {tag:?}"));
                }
                let mut at = name.span.end;
                for attribute in &el.attributes {
                    let (span, name, value) =
                        (attribute.span(), attribute.name.span, attribute.value.span);
                    // The closing quote follows the value, then the tag's `>`
                    if at > span.start
                        || span.end >= tag.end
                        || ![span.start, name.start, name.end, value.start, value.end, span.end]
                            .is_sorted()
                    {
                        return Err(format!(
                            "attribute {span:?}, name {name:?} and value {value:?} after {at} in {tag:?}"
                        ));
                    }
                    at = span.end;
                }
                match (el.self_closing, el.end_tag) {
                    (true, None) if parent.first_child.is_none() && tag == parent.span => {}
                    (false, Some(end_tag))
                        if tag.end <= end_tag.span.start
                            && end_tag.span.end == parent.span.end
                            && end_tag.span.start <= end_tag.name.start
                            && end_tag.name.end <= end_tag.span.end => {}
                    _ => {
                        return Err(format!(
                            "self_closing {} and end tag {:?} in {:?}",
                            el.self_closing, el.end_tag, parent.span
                        ));
                    }
                }
                el.span()
            }
            NodeKind::Document => {
                let (mut has_root, mut has_doctype) = (false, false);
                for (index, (child, node)) in root.children(id).enumerate() {
                    match &node.kind {
                        NodeKind::XmlDeclaration(_) if index != 0 || node.span.start != 0 => {
                            return Err(format!("{child:?}: XML declaration not first"));
                        }
                        NodeKind::DocType(_) if has_doctype || has_root => {
                            return Err(format!("{child:?}: misplaced DOCTYPE"));
                        }
                        NodeKind::DocType(_) => has_doctype = true,
                        NodeKind::Element(_) if has_root => {
                            return Err(format!("{child:?}: second root"));
                        }
                        NodeKind::Element(_) => has_root = true,
                        NodeKind::Text(_)
                        | NodeKind::Reference(_)
                        | NodeKind::Cdata(_)
                        | NodeKind::Document => {
                            return Err(format!("{child:?}: {:?} at document level", node.kind));
                        }
                        _ => {}
                    }
                }
                if !has_root {
                    return Err("no root element".to_owned());
                }
                parent.span
            }
            NodeKind::XmlDeclaration(declaration) => {
                // After `<?xml`; before `?>`
                let mut at = parent.span.start + 5;
                for attribute in &declaration.attributes {
                    let (name, value) = (attribute.name.span, attribute.value.span);
                    if ![at, name.start, name.end, value.start, value.end].is_sorted()
                        || value.end + 3 > parent.span.end
                    {
                        return Err(format!(
                            "declaration attribute {name:?} {value:?} after {at} in {:?}",
                            parent.span
                        ));
                    }
                    at = value.end + 1;
                }
                parent.span
            }
            NodeKind::DocType(doctype) => {
                let mut parts = vec![doctype.name];
                if let Some(external) = &doctype.external_id {
                    if (external.kind == ExternalIdKind::Public) != external.public_id.is_some() {
                        return Err("PUBLIC and its public literal disagree".to_owned());
                    }
                    parts.extend(external.public_id.map(|literal| literal.span));
                    parts.push(external.system_id.span);
                }
                parts.extend(doctype.internal_subset);
                let sorted = parts
                    .iter()
                    .all(|p| parent.span.start + 9 < p.start && p.end < parent.span.end)
                    && parts.windows(2).all(|w| w[0].end < w[1].start);
                if doctype.name.is_empty() || !sorted {
                    return Err(format!("doctype parts {parts:?} in {:?}", parent.span));
                }
                parent.span
            }
            NodeKind::Text(text) => {
                let content = text.content;
                if !(parent.span.start <= content.start
                    && content.start <= content.end
                    && content.end <= parent.span.end)
                {
                    return Err(format!("text content {content:?} in {:?}", parent.span));
                }
                parent.span
            }
            NodeKind::Comment(comment) => {
                // `<!--` and `-->`
                if comment.content.start < parent.span.start + 4
                    || comment.content.end + 3 != parent.span.end
                {
                    return Err(format!(
                        "comment content {:?} in {:?}",
                        comment.content, parent.span
                    ));
                }
                parent.span
            }
            NodeKind::Cdata(cdata) => {
                // `<![CDATA[` and `]]>`
                if cdata.content.start != parent.span.start + 9
                    || cdata.content.end + 3 != parent.span.end
                {
                    return Err(format!("cdata content {:?} in {:?}", cdata.content, parent.span));
                }
                parent.span
            }
            NodeKind::ProcessingInstruction(pi) => {
                let (target, data) = (pi.target(parent.span), pi.data(parent.span));
                if target.is_empty() || ![target.end, data.start, data.end].is_sorted() {
                    return Err(format!(
                        "target {target:?} and data {data:?} in {:?}",
                        parent.span
                    ));
                }
                parent.span
            }
            NodeKind::Reference(_) => parent.span,
        };
        let mut at = inner.start;
        let mut prev = None;
        let mut kinds = ContentKinds::empty();
        for (child, node) in root.children(id) {
            if node.parent != Some(id) {
                return Err(format!("{child:?} links to parent {:?}, not {id:?}", node.parent));
            }
            let span = node.span;
            if !(at <= span.start && span.start < span.end && span.end <= inner.end) {
                return Err(format!("{span:?} after {at} in {inner:?}"));
            }
            at = span.end;
            prev = Some(child);
            kinds.insert(content_kind(node));
            stack.push(child);
        }
        if parent.last_child != prev {
            return Err(format!(
                "{id:?} ends at {:?}, its last child is {prev:?}",
                parent.last_child
            ));
        }
        if let NodeKind::Element(el) = &parent.kind
            && el.kinds != kinds
        {
            return Err(format!("{id:?}: kinds {:?}, its children's {kinds:?}", el.kinds));
        }
    }
    Ok(())
}

/// The first broken invariant that reads the source: spans on character boundaries,
/// an end tag named as its start tag, a reference written `&…;`.
pub fn check_source(root: &Root<'_>, source: &str) -> Result<(), String> {
    let boundary = |at: u32| source.is_char_boundary(at as usize);
    let on_boundaries = |span: Span| {
        span.end as usize <= source.len() && boundary(span.start) && boundary(span.end)
    };
    for (index, node) in root.nodes.iter().enumerate().skip(1) {
        let id = NodeId::from_index(index);
        if !on_boundaries(node.span) {
            return Err(format!("{id:?}: {:?} is off a character boundary", node.span));
        }
        match &node.kind {
            NodeKind::Element(el) => {
                if let Some(end_tag) = el.end_tag
                    && end_tag.name.slice(source) != el.name.span.slice(source)
                {
                    return Err(format!(
                        "{id:?}: end tag name {:?} differs from {:?}",
                        end_tag.name, el.name.span
                    ));
                }
            }
            NodeKind::Text(text) if !on_boundaries(text.content) => {
                return Err(format!(
                    "{id:?}: text content {:?} is off a character boundary",
                    text.content
                ));
            }
            NodeKind::Reference(_) => {
                let written = node.span.slice(source);
                if !(written.len() > 2 && written.starts_with('&') && written.ends_with(';')) {
                    return Err(format!("{id:?}: reference {written:?}"));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn content_kind(node: &Node<'_>) -> ContentKinds {
    match &node.kind {
        NodeKind::Text(text) if text.is_whitespace_only() => ContentKinds::WHITESPACE,
        NodeKind::Text(_) => ContentKinds::TEXT,
        NodeKind::Reference(_) => ContentKinds::REFERENCE,
        NodeKind::Cdata(_) => ContentKinds::CDATA,
        NodeKind::Comment(_) => ContentKinds::COMMENT,
        NodeKind::ProcessingInstruction(_) => ContentKinds::PI,
        NodeKind::Element(_) => ContentKinds::ELEMENT,
        // Not content of an element
        NodeKind::Document | NodeKind::XmlDeclaration(_) | NodeKind::DocType(_) => {
            ContentKinds::empty()
        }
    }
}
