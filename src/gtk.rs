//! GtkBuilder `.ui` file model: XML widget-tree parser.
//!
//! Faithful to the GtkBuilder format used across GTK apps and glade
//! files: `<interface>` root, `<object class="..." id="...">` widgets,
//! `<property name="...">text</property>` and
//! `<property name="..."><attribute name="...">v</attribute></property>`
//! forms, `<packing>` container hints, `<child>`/`<child type="...">`
//! widget placement, `<signal name="..." handler="..."/>`,
//! `<template class="..." parent="...">` composite widgets, and
//! `<requires lib="gtk+" version="3.20"/>` declarations.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

/// A parsed property value.
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    /// Text content (`<property>text</property>`).
    Text(String),
    /// `<attribute name="x">v</attribute>` entries.
    Attributes(BTreeMap<String, String>),
    /// `<accessibility>`/nested markup — kept as raw inner text.
    Raw(String),
}

/// A `<signal>` element.
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    /// Signal name (e.g. "clicked").
    pub name: String,
    /// Handler function name.
    pub handler: String,
    /// Object the handler is swapped onto (optional).
    pub object: Option<String>,
    /// Connect after flag.
    pub after: bool,
    /// Swapped flag.
    pub swapped: bool,
}

/// One widget/object node.
#[derive(Debug, Clone)]
pub struct UiObject {
    /// GTK class (e.g. "GtkButton", "GtkBox").
    pub class: String,
    /// `id` attribute (optional).
    pub id: Option<String>,
    /// Properties.
    pub properties: BTreeMap<String, PropValue>,
    /// Signals connected on this object.
    pub signals: Vec<Signal>,
    /// Nested `<child>` entries: (child-type attr or "", object).
    pub children: Vec<(Option<String>, UiObject)>,
    /// `<packing>` options applying to this object within its parent.
    pub packing: Vec<(String, String)>,
    /// `<template>` parent class if this object is a template.
    pub template_parent: Option<String>,
}

/// Whole parsed .ui file.
#[derive(Debug, Clone, Default)]
pub struct UiFile {
    /// `<interface domain="..." version="...">` attrs.
    pub domain: Option<String>,
    pub version: Option<String>,
    /// `<requires lib="gtk+" version="3.20"/>` entries.
    pub requires: Vec<(String, String)>,
    /// Top-level objects (toplevels and templates).
    pub objects: Vec<UiObject>,
}

impl UiFile {
    /// Find an object by id anywhere in the tree.
    pub fn find_by_id(&self, id: &str) -> Option<&UiObject> {
        fn walk<'a>(o: &'a UiObject, id: &str) -> Option<&'a UiObject> {
            if o.id.as_deref() == Some(id) {
                return Some(o);
            }
            for (_, c) in &o.children {
                if let Some(f) = walk(c, id) {
                    return Some(f);
                }
            }
            None
        }
        self.objects.iter().find_map(|o| walk(o, id))
    }

    /// All objects with a given class.
    pub fn find_by_class(&self, class: &str) -> Vec<&UiObject> {
        fn walk<'a>(o: &'a UiObject, class: &str, out: &mut Vec<&'a UiObject>) {
            if o.class == class {
                out.push(o);
            }
            for (_, c) in &o.children {
                walk(c, class, out);
            }
        }
        let mut out = Vec::new();
        for o in &self.objects {
            walk(o, class, &mut out);
        }
        out
    }
}

// ---------- tokenizer ----------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Open {
        name: String,
        attrs: BTreeMap<String, String>,
    },
    Close {
        name: String,
    },
    SelfClose {
        name: String,
        attrs: BTreeMap<String, String>,
    },
    Text(String),
}

fn parse_attrs(s: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-' || b[i] == b'_') {
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        let key = &s[start..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
            let q = b[i];
            i += 1;
            let vstart = i;
            while i < b.len() && b[i] != q {
                i += 1;
            }
            map.insert(key.to_string(), s[vstart..i].to_string());
            i += 1;
        }
    }
    map
}

fn tokenize(xml: &str) -> Vec<Tok> {
    let mut toks = Vec::new();
    let b = xml.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            if xml[i..].starts_with("<!--") {
                match xml[i..].find("-->") {
                    Some(e) => {
                        i += e + 3;
                        continue;
                    }
                    None => break,
                }
            }
            if xml[i..].starts_with("<?") || xml[i..].starts_with("<!") {
                match xml[i..].find('>') {
                    Some(e) => {
                        i += e + 1;
                        continue;
                    }
                    None => break,
                }
            }
            let mut j = i + 1;
            let mut quote = 0u8;
            while j < b.len() {
                let c = b[j];
                if quote != 0 {
                    if c == quote {
                        quote = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    break;
                }
                j += 1;
            }
            let inner = xml[i + 1..j.min(b.len())].trim();
            let closing = inner.starts_with('/');
            let inner = inner.trim_start_matches('/').trim();
            let self_close = !closing && inner.ends_with('/');
            let inner = inner.trim_end_matches('/').trim();
            if !inner.is_empty() {
                let sp = inner.find(char::is_whitespace);
                let (name, attr_src) = match sp {
                    Some(p) => (&inner[..p], &inner[p..]),
                    None => (inner, ""),
                };
                let name = name.to_string();
                let attrs = parse_attrs(attr_src);
                if closing {
                    toks.push(Tok::Close { name });
                } else if self_close {
                    toks.push(Tok::SelfClose { name, attrs });
                } else {
                    toks.push(Tok::Open { name, attrs });
                }
            }
            i = (j + 1).min(b.len());
        } else {
            let start = i;
            while i < b.len() && b[i] != b'<' {
                i += 1;
            }
            let text = xml[start..i].trim();
            if !text.is_empty() {
                toks.push(Tok::Text(text.to_string()));
            }
        }
    }
    toks
}

// ---------- parser ----------

/// Parser state: stack of open elements. Each frame knows what it's
/// collecting into.
enum Frame {
    /// Inside `<interface>` or other container — objects attach to
    /// `pending_child` when inside a `<child>`.
    Root,
    /// Inside an `<object>` being built.
    Object(UiObject),
    /// Inside `<property name="...">` collecting text/attributes.
    Property {
        name: String,
        attrs_seen: BTreeMap<String, String>,
        text: String,
    },
    /// Inside `<attribute name="...">` within a property.
    Attribute { name: String, text: String },
    /// Inside `<packing>` collecting `<property>` child elements.
    Packing(Vec<(String, String)>),
    /// Inside `<child>` awaiting its `<object>`.
    Child,
    /// Inside `<signal .../>` — self-closing, no frame needed.
    /// Inside `<template>` — behaves like object but tagged.
    Template { obj: UiObject },
}

/// Parse a GtkBuilder .ui document.
pub fn parse(xml: &str) -> Result<UiFile, String> {
    let toks = tokenize(xml);
    let mut file = UiFile::default();
    let mut stack: Vec<Frame> = vec![Frame::Root];
    let mut pending_child: Option<Option<String>> = None; // child type awaiting object
    let mut pending_packing: Option<Vec<(String, String)>> = None;

    fn attach_object(
        stack: &mut Vec<Frame>,
        file: &mut UiFile,
        mut obj: UiObject,
        child_type: Option<String>,
        packing: Option<Vec<(String, String)>>,
    ) {
        obj.packing = packing.unwrap_or_default();
        // find nearest Object/Template frame to attach as child
        for frame in stack.iter_mut().rev() {
            match frame {
                Frame::Object(parent) => {
                    parent.children.push((child_type, obj));
                    return;
                }
                Frame::Template { obj: parent, .. } => {
                    parent.children.push((child_type, obj));
                    return;
                }
                _ => continue,
            }
        }
        file.objects.push(obj);
    }

    let mut idx = 0;
    while idx < toks.len() {
        let tok = toks[idx].clone();
        idx += 1;
        match tok {
            Tok::Open { name, attrs } => match name.as_str() {
                "interface" => {
                    file.domain = attrs.get("domain").cloned();
                    file.version = attrs.get("version").cloned();
                }
                "requires" => {
                    file.requires.push((
                        attrs.get("lib").cloned().unwrap_or_default(),
                        attrs.get("version").cloned().unwrap_or_default(),
                    ));
                }
                "object" => {
                    let obj = UiObject {
                        class: attrs.get("class").cloned().unwrap_or_default(),
                        id: attrs.get("id").cloned(),
                        properties: BTreeMap::new(),
                        signals: Vec::new(),
                        children: Vec::new(),
                        packing: Vec::new(),
                        template_parent: None,
                    };
                    stack.push(Frame::Object(obj));
                }
                "template" => {
                    let obj = UiObject {
                        class: attrs.get("class").cloned().unwrap_or_default(),
                        id: attrs.get("id").cloned(),
                        properties: BTreeMap::new(),
                        signals: Vec::new(),
                        children: Vec::new(),
                        packing: Vec::new(),
                        template_parent: attrs.get("parent").cloned(),
                    };
                    stack.push(Frame::Template { obj });
                }
                "child" => {
                    pending_child = Some(attrs.get("type").cloned());
                    stack.push(Frame::Child);
                }
                "packing" => {
                    stack.push(Frame::Packing(Vec::new()));
                }
                "property" => {
                    stack.push(Frame::Property {
                        name: attrs.get("name").cloned().unwrap_or_default(),
                        attrs_seen: BTreeMap::new(),
                        text: String::new(),
                    });
                }
                "attribute" => {
                    // only meaningful inside <property>
                    if matches!(stack.last(), Some(Frame::Property { .. })) {
                        stack.push(Frame::Attribute {
                            name: attrs.get("name").cloned().unwrap_or_default(),
                            text: String::new(),
                        });
                    }
                }
                "signal" => {
                    let sig = Signal {
                        name: attrs.get("name").cloned().unwrap_or_default(),
                        handler: attrs.get("handler").cloned().unwrap_or_default(),
                        object: attrs.get("object").cloned(),
                        after: attrs.get("after").map(|v| v == "yes").unwrap_or(false),
                        swapped: attrs.get("swapped").map(|v| v == "yes").unwrap_or(false),
                    };
                    attach_signal(&mut stack, sig);
                }
                _ => {
                    // unknown element — skip subtree
                    let mut depth = 1;
                    while idx < toks.len() && depth > 0 {
                        match &toks[idx] {
                            Tok::Open { .. } => depth += 1,
                            Tok::Close { .. } => depth -= 1,
                            Tok::SelfClose { .. } | Tok::Text(_) => {}
                        }
                        idx += 1;
                    }
                }
            },
            Tok::SelfClose { name, attrs } => match name.as_str() {
                "requires" => {
                    file.requires.push((
                        attrs.get("lib").cloned().unwrap_or_default(),
                        attrs.get("version").cloned().unwrap_or_default(),
                    ));
                }
                "signal" => {
                    let sig = Signal {
                        name: attrs.get("name").cloned().unwrap_or_default(),
                        handler: attrs.get("handler").cloned().unwrap_or_default(),
                        object: attrs.get("object").cloned(),
                        after: attrs.get("after").map(|v| v == "yes").unwrap_or(false),
                        swapped: attrs.get("swapped").map(|v| v == "yes").unwrap_or(false),
                    };
                    attach_signal(&mut stack, sig);
                }
                _ => {}
            },
            Tok::Text(text) => {
                let target = match stack.last_mut() {
                    Some(Frame::Property { text: t, .. })
                    | Some(Frame::Attribute { text: t, .. }) => Some(t),
                    _ => None,
                };
                if let Some(t) = target {
                    if !t.is_empty() {
                        t.push('\n');
                    }
                    t.push_str(&text);
                }
            }
            Tok::Close { name } => match name.as_str() {
                "object" => {
                    if let Some(Frame::Object(obj)) = stack.pop() {
                        let ct = pending_child.take().flatten();
                        let pk = pending_packing.take();
                        attach_object(&mut stack, &mut file, obj, ct, pk);
                    }
                }
                "template" => {
                    if let Some(Frame::Template { obj }) = stack.pop() {
                        let ct = pending_child.take().flatten();
                        let pk = pending_packing.take();
                        attach_object(&mut stack, &mut file, obj, ct, pk);
                    }
                }
                "child" => {
                    // <packing> follows </object> inside <child>; apply
                    // collected packing props to the last attached child.
                    if matches!(stack.pop(), Some(Frame::Child)) {
                        if let Some(props) = pending_packing.take() {
                            for frame in stack.iter_mut().rev() {
                                match frame {
                                    Frame::Object(parent) | Frame::Template { obj: parent } => {
                                        if let Some((_, child)) = parent.children.last_mut() {
                                            child.packing = props;
                                        }
                                        break;
                                    }
                                    _ => continue,
                                }
                            }
                        }
                    }
                }
                "packing" => {
                    if let Some(Frame::Packing(props)) = stack.pop() {
                        pending_packing = Some(props);
                    }
                }
                "property" => {
                    if let Some(Frame::Property {
                        name,
                        attrs_seen,
                        text,
                    }) = stack.pop()
                    {
                        let value = if !attrs_seen.is_empty() {
                            PropValue::Attributes(attrs_seen)
                        } else {
                            PropValue::Text(text.trim().to_string())
                        };
                        attach_property(&mut stack, name, value);
                    }
                }
                "attribute" => {
                    if let Some(Frame::Attribute { name, text }) = stack.pop() {
                        if let Some(Frame::Property { attrs_seen, .. }) = stack.last_mut() {
                            attrs_seen.insert(name, text.trim().to_string());
                        }
                    }
                }
                _ => {
                    // pop until matching open or Root
                    while let Some(f) = stack.last() {
                        let matches = match (f, name.as_str()) {
                            (Frame::Object(_), "object")
                            | (Frame::Template { .. }, "template")
                            | (Frame::Child { .. }, "child")
                            | (Frame::Packing(_), "packing")
                            | (Frame::Property { .. }, "property") => true,
                            _ => false,
                        };
                        if matches {
                            stack.pop();
                            break;
                        }
                        if matches!(f, Frame::Root) {
                            break;
                        }
                        stack.pop();
                    }
                }
            },
        }
    }
    Ok(file)
}

fn attach_signal(stack: &mut [Frame], sig: Signal) {
    for frame in stack.iter_mut().rev() {
        match frame {
            Frame::Object(o) => {
                o.signals.push(sig);
                return;
            }
            Frame::Template { obj } => {
                obj.signals.push(sig);
                return;
            }
            Frame::Property { .. }
            | Frame::Packing(_)
            | Frame::Child { .. }
            | Frame::Attribute { .. }
            | Frame::Root => continue,
        }
    }
}

fn attach_property(stack: &mut [Frame], name: String, value: PropValue) {
    // property belongs to nearest enclosing object/template; if inside
    // <packing>, it becomes a packing option (string form only).
    for frame in stack.iter_mut().rev() {
        match frame {
            Frame::Packing(props) => {
                if let PropValue::Text(t) = &value {
                    props.push((name, t.clone()));
                }
                return;
            }
            Frame::Object(o) => {
                o.properties.insert(name, value);
                return;
            }
            Frame::Template { obj } => {
                obj.properties.insert(name, value);
                return;
            }
            Frame::Property { .. }
            | Frame::Child { .. }
            | Frame::Attribute { .. }
            | Frame::Root => continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UI: &str = r#"<?xml version="1.0"?>
<interface>
  <requires lib="gtk+" version="3.20"/>
  <object class="GtkWindow" id="main_window">
    <property name="title">Hello</property>
    <property name="default-width">400</property>
    <child>
      <object class="GtkButton" id="ok_btn">
        <property name="label">OK</property>
        <signal name="clicked" handler="on_ok_clicked"/>
      </object>
      <packing>
        <property name="expand">True</property>
      </packing>
    </child>
  </object>
  <object class="GtkDialog" id="dlg">
    <template class="MyDialog" parent="GtkDialog">
      <property name="visible">False</property>
    </template>
  </object>
</interface>"#;

    #[test]
    fn parses_objects() {
        let ui = parse(UI).unwrap();
        assert_eq!(ui.requires.len(), 1);
        assert_eq!(ui.objects.len(), 2);
        let win = &ui.objects[0];
        assert_eq!(win.class, "GtkWindow");
        assert_eq!(win.id.as_deref(), Some("main_window"));
        assert!(matches!(win.properties["title"], PropValue::Text(ref t) if t == "Hello"));
        // button nested under window via child
        assert_eq!(win.children.len(), 1);
        let (ctype, btn) = &win.children[0];
        assert_eq!(ctype, &None);
        assert_eq!(btn.class, "GtkButton");
        assert_eq!(btn.signals.len(), 1);
        assert_eq!(btn.signals[0].handler, "on_ok_clicked");
        // packing applied to the button
        assert!(btn
            .packing
            .iter()
            .any(|(k, v)| k == "expand" && v == "True"));
    }

    #[test]
    fn find_by_id() {
        let ui = parse(UI).unwrap();
        let btn = ui.find_by_id("ok_btn").unwrap();
        assert_eq!(btn.class, "GtkButton");
        assert!(ui.find_by_id("nope").is_none());
    }

    #[test]
    fn template_parent() {
        let ui = parse(UI).unwrap();
        let dlg = ui.find_by_id("dlg").unwrap();
        // template child carries parent class
        let tmpl = &dlg.children[0].1;
        assert_eq!(tmpl.template_parent.as_deref(), Some("GtkDialog"));
    }
}
