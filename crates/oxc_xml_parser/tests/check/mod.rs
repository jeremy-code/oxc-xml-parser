//! The AST invariants a formatter relies on, shared by `tests/ast.rs` and `tasks/sig` (the differential fuzz):
//!
//! - links are consistent: every `next` chain ends at its parent's `last_child`, every child's `parent` is its parent;
//! - siblings are ordered, disjoint and inside their parent (inside the content of an element);
//! - attributes are ordered and inside the start tag, and each holds its name, then its value;
//! - a node's span is never empty, starts and ends on a character boundary, and a `Reference` span is exactly `&...;`;
//! - an element's end-tag name is byte-equal to its start name, and a self-closing element has no end tag and no children;
//! - `kinds` equals the kinds of the element's actual children;
//! - the document holds, in order, an optional XML declaration (at offset 0), misc, at most one DOCTYPE, exactly one element, misc;
//! - an XML declaration's attributes and a DOCTYPE's name, literals and internal subset are ordered and inside the node.
//!
//! Iterative over the node list, so deep nesting cannot overflow the stack.

use oxc_xml_parser::ast::{ContentKinds, ExternalIdKind, Node, NodeId, NodeKind, Root};

/// The first broken invariant in the tree.
pub fn check(root: &Root<'_>, source: &str) -> Result<(), String> {
    for index in 0..root.nodes.len() {
        check_node(root, source, NodeId::from_index(index))?;
    }
    Ok(())
}

fn check_node(root: &Root<'_>, source: &str, id: NodeId) -> Result<(), String> {
    let node = &root[id];
    let span = node.span;
    let boundary = |at: u32| source.is_char_boundary(at as usize);
    if id != NodeId::DOCUMENT {
        if span.is_empty()
            || !boundary(span.start)
            || !boundary(span.end)
            || span.end as usize > source.len()
        {
            return Err(format!("{id:?}: bad span {span:?}"));
        }
        if node.parent.is_none() {
            return Err(format!("{id:?}: no parent"));
        }
    }

    // Children: links, order, containment
    let (inner_start, inner_end) = match &node.kind {
        NodeKind::Element(element) => {
            let content = element.span();
            (content.start, content.end)
        }
        _ => (span.start, span.end),
    };
    let mut end = inner_start;
    let mut last = None;
    let mut kinds = ContentKinds::empty();
    for (child_id, child) in root.children(id) {
        if child.parent != Some(id) {
            return Err(format!("{child_id:?}: parent {:?}, not {id:?}", child.parent));
        }
        if child.span.start < end || child.span.end > inner_end {
            return Err(format!(
                "{child_id:?}: {:?} is out of order or outside {id:?}",
                child.span
            ));
        }
        end = child.span.end;
        last = Some(child_id);
        kinds.insert(kind_of(child));
    }
    if node.last_child != last {
        return Err(format!(
            "{id:?}: last_child {:?}, but the chain ends at {last:?}",
            node.last_child
        ));
    }

    match &node.kind {
        NodeKind::Element(element) => {
            let tag = element.start_tag;
            if tag.start != span.start || tag.end > span.end {
                return Err(format!("{id:?}: start tag {tag:?} in {span:?}"));
            }
            let mut at = element.name.span.end;
            if element.name.span.start <= tag.start
                || !(element.name.local_start >= element.name.span.start
                    && element.name.local_start <= element.name.span.end)
            {
                return Err(format!("{id:?}: name {:?}", element.name));
            }
            for attribute in &element.attributes {
                let name = attribute.name.span;
                let value = attribute.value.span;
                // The closing quote follows the value
                if ![at, name.start, name.end, value.start, value.end].is_sorted()
                    || value.end >= tag.end
                {
                    return Err(format!("{id:?}: attribute {name:?} {value:?} after {at}"));
                }
                at = value.end + 1;
            }
            match (element.self_closing, element.end_tag) {
                (true, None) => {
                    if node.first_child.is_some() || tag != span {
                        return Err(format!("{id:?}: self-closing with children or an end tag"));
                    }
                }
                (false, Some(end_tag)) => {
                    let (a, b) = (end_tag.name, element.name.span);
                    if a.slice(source) != b.slice(source) {
                        return Err(format!("{id:?}: end tag name {a:?} differs from {b:?}"));
                    }
                    if end_tag.span.end != span.end || end_tag.span.start < tag.end {
                        return Err(format!("{id:?}: end tag {:?} in {span:?}", end_tag.span));
                    }
                }
                _ => return Err(format!("{id:?}: self_closing and end_tag disagree")),
            }
            if element.kinds != kinds {
                return Err(format!("{id:?}: kinds {:?}, children {kinds:?}", element.kinds));
            }
        }
        NodeKind::Document => {
            // Order: declaration (first, at 0), then misc and at most one DOCTYPE, then exactly one element, then misc.
            let (mut has_root, mut doctype, mut index) = (false, false, 0);
            for (child_id, child) in root.children(id) {
                match &child.kind {
                    NodeKind::XmlDeclaration(_) if index != 0 || child.span.start != 0 => {
                        return Err(format!("{child_id:?}: XML declaration not first"));
                    }
                    NodeKind::DocType(_) if doctype || has_root => {
                        return Err(format!("{child_id:?}: misplaced DOCTYPE"));
                    }
                    NodeKind::DocType(_) => doctype = true,
                    NodeKind::Element(_) if has_root => {
                        return Err(format!("{child_id:?}: second root"));
                    }
                    NodeKind::Element(_) => has_root = true,
                    NodeKind::Text(_)
                    | NodeKind::Reference(_)
                    | NodeKind::Cdata(_)
                    | NodeKind::Document => {
                        return Err(format!("{child_id:?}: {:?} at document level", child.kind));
                    }
                    _ => {}
                }
                index += 1;
            }
            if !has_root {
                return Err("no root element".to_owned());
            }
        }
        NodeKind::XmlDeclaration(declaration) => {
            let mut at = span.start + 5;
            for attribute in &declaration.attributes {
                let (name, value) = (attribute.name.span, attribute.value.span);
                if ![at, name.start, name.end, value.start, value.end].is_sorted()
                    || value.end + 3 > span.end
                {
                    return Err(format!(
                        "{id:?}: declaration attribute {name:?} {value:?} after {at}"
                    ));
                }
                at = value.end + 1;
            }
        }
        NodeKind::DocType(doctype) => {
            let mut parts = vec![doctype.name];
            if let Some(external) = &doctype.external_id {
                parts.extend(external.public_id.map(|q| q.span));
                parts.push(external.system_id.span);
                if (external.kind == ExternalIdKind::Public) != external.public_id.is_some() {
                    return Err(format!("{id:?}: PUBLIC and its public literal disagree"));
                }
            }
            parts.extend(doctype.internal_subset);
            let sorted = parts.iter().all(|p| span.start + 9 < p.start && p.end < span.end)
                && parts.windows(2).all(|w| w[0].end < w[1].start);
            if doctype.name.is_empty() || !sorted {
                return Err(format!("{id:?}: doctype parts {parts:?} in {span:?}"));
            }
        }
        NodeKind::Reference(_) => {
            let text = span.slice(source);
            if !(text.starts_with('&') && text.ends_with(';') && text.len() > 2) {
                return Err(format!("{id:?}: reference {text:?}"));
            }
        }
        NodeKind::Text(text) => {
            let c = text.content;
            if !(span.start <= c.start && c.start <= c.end && c.end <= span.end) {
                return Err(format!("{id:?}: text content {c:?} in {span:?}"));
            }
            if !c.is_empty() && (!boundary(c.start) || !boundary(c.end)) {
                return Err(format!("{id:?}: text content {c:?} off a character boundary"));
            }
        }
        NodeKind::Comment(comment)
            if comment.content.start < span.start + 4 || comment.content.end + 3 != span.end =>
        {
            return Err(format!("{id:?}: comment content {:?} in {span:?}", comment.content));
        }
        NodeKind::Cdata(cdata)
            if cdata.content.start != span.start + 9 || cdata.content.end + 3 != span.end =>
        {
            return Err(format!("{id:?}: cdata content {:?} in {span:?}", cdata.content));
        }
        NodeKind::ProcessingInstruction(pi) => {
            let (target, data) = (pi.target(span), pi.data(span));
            if target.is_empty() || ![target.end, data.start, data.end].is_sorted() {
                return Err(format!("{id:?}: target {target:?}, data {data:?}"));
            }
        }
        _ => {}
    }
    Ok(())
}

fn kind_of(node: &Node<'_>) -> ContentKinds {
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
