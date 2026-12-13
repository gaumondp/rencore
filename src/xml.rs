//! A small XML writer that formats its output like Qt's `QXmlStreamWriter`
//! with auto-formatting and an indent of two spaces, so the output can be
//! compared byte for byte with the original Enc2MusicXML.

/// Escapes text for XML content or attribute values.
fn escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

#[derive(Debug)]
struct Open {
    name: String,
    has_children: bool,
    has_text: bool,
}

/// Streaming XML writer with two-space indentation.
#[derive(Debug, Default)]
pub struct XmlWriter {
    out: String,
    stack: Vec<Open>,
    /// A start tag has been written without its closing `>`.
    pending: bool,
}

impl XmlWriter {
    /// Creates an empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes the XML declaration and the document type line.
    pub fn begin(&mut self, doctype: &str) {
        self.out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        self.out.push_str(doctype);
        self.out.push('\n');
    }

    fn close_pending(&mut self) {
        if self.pending {
            self.out.push('>');
            self.pending = false;
        }
    }

    fn indent(&mut self, depth: usize) {
        self.out.push('\n');
        for _ in 0..depth {
            self.out.push_str("  ");
        }
    }

    /// Starts an element. Attributes may follow until content is written.
    pub fn start(&mut self, name: &str) {
        self.close_pending();
        if let Some(parent) = self.stack.last_mut() {
            parent.has_children = true;
            if !parent.has_text {
                let depth = self.stack.len();
                self.indent(depth);
            }
        }
        self.out.push('<');
        self.out.push_str(name);
        self.stack.push(Open {
            name: name.to_string(),
            has_children: false,
            has_text: false,
        });
        self.pending = true;
    }

    /// Adds an attribute to the element just started.
    pub fn attr(&mut self, name: &str, value: &str) {
        debug_assert!(self.pending, "attribute outside a start tag");
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        escape(value, &mut self.out);
        self.out.push('"');
    }

    /// Ends the current element.
    pub fn end(&mut self) {
        let open = self.stack.pop().expect("end() without start()");
        if self.pending {
            self.out.push_str("/>");
            self.pending = false;
        } else {
            if open.has_children && !open.has_text {
                let depth = self.stack.len();
                self.indent(depth);
            }
            self.out.push_str("</");
            self.out.push_str(&open.name);
            self.out.push('>');
        }
    }

    /// Writes character data inside the current element.
    pub fn characters(&mut self, text: &str) {
        self.close_pending();
        if let Some(open) = self.stack.last_mut() {
            open.has_text = true;
        }
        escape(text, &mut self.out);
    }

    /// Writes `<name>text</name>`, even for empty text.
    pub fn text_element(&mut self, name: &str, text: &str) {
        self.start(name);
        self.characters(text);
        self.end();
    }

    /// Writes `<name/>`.
    pub fn empty(&mut self, name: &str) {
        self.start(name);
        self.end();
    }

    /// Writes `<name>number</name>`.
    pub fn int_element(&mut self, name: &str, value: i64) {
        self.text_element(name, &value.to_string());
    }

    /// Closes every open element, ends the document with a newline and
    /// returns the text.
    pub fn finish(mut self) -> String {
        while !self.stack.is_empty() {
            self.end();
        }
        self.out.push('\n');
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nests_with_two_space_indent_and_inline_text() {
        let mut w = XmlWriter::new();
        w.start("a");
        w.text_element("b", "x");
        w.start("c");
        w.empty("d");
        w.end();
        assert_eq!(w.finish(), "<a>\n  <b>x</b>\n  <c>\n    <d/>\n  </c>\n</a>\n");
    }

    #[test]
    fn element_without_content_collapses_and_keeps_attributes() {
        let mut w = XmlWriter::new();
        w.start("r");
        w.start("tuplet");
        w.attr("type", "start");
        w.end();
        assert_eq!(w.finish(), "<r>\n  <tuplet type=\"start\"/>\n</r>\n");
    }

    #[test]
    fn empty_text_element_is_not_collapsed() {
        let mut w = XmlWriter::new();
        w.start("w");
        w.text_element("work-title", "");
        assert_eq!(w.finish(), "<w>\n  <work-title></work-title>\n</w>\n");
    }

    #[test]
    fn escapes_markup_in_text_and_attributes() {
        let mut w = XmlWriter::new();
        w.start("a");
        w.attr("k", "\"<&>\"");
        w.characters("1 < 2 & 3 > 2");
        assert_eq!(
            w.finish(),
            "<a k=\"&quot;&lt;&amp;&gt;&quot;\">1 &lt; 2 &amp; 3 &gt; 2</a>\n"
        );
    }
}
