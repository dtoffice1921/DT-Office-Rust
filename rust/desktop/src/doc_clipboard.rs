//! Full-package DOCX clipboard, scoped to this running DT Office instance.
//! OS HTML contains a random, non-secret marker plus escaped plain text.
//! Never infer rich ownership from plain text alone: clipboard replacement
//! with the same text must still prevent stale package pastes.
use crate::document::Document;

#[derive(Default)]
pub struct WholeClipboard {
    packet: Option<Packet>,
    native: Option<arboard::Clipboard>,
    #[cfg(test)]
    memory: Option<(Option<String>, String)>,
}
struct Packet {
    bytes: Vec<u8>,
    html: String,
    text: String,
}
fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n")
}
impl WholeClipboard {
    fn backend(&mut self) -> Result<&mut arboard::Clipboard, String> {
        if self.native.is_none() {
            self.native = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        Ok(self.native.as_mut().unwrap())
    }
    fn write_html(&mut self, html: &str, text: &str) -> Result<(), String> {
        #[cfg(test)]
        if let Some(m) = self.memory.as_mut() {
            *m = (Some(html.to_owned()), text.to_owned());
            return Ok(());
        }
        self.backend()?
            .set_html(html, Some(text))
            .map_err(|e| e.to_string())
    }
    fn readback(&mut self) -> Result<(String, String), String> {
        #[cfg(test)]
        if let Some((html, text)) = &self.memory {
            return Ok((html.clone().ok_or("Không có HTML")?, text.clone()));
        }
        let native = self.backend()?;
        let html = native.get().html().map_err(|e| e.to_string())?;
        let text = native.get_text().map_err(|e| e.to_string())?;
        Ok((html, text))
    }
    pub fn copy_document(&mut self, doc: &Document) -> Result<(), String> {
        // Clear stale package even if this copy fails.
        self.packet = None;
        let bytes = doc.docx_snapshot()?;
        let text = doc.docx_plain_fallback()?;
        let nonce = uuid::Uuid::new_v4().to_string();
        let marker = format!("dt-office-docx-{nonce}");
        let escaped = quick_xml::escape::escape(&text);
        let html = format!(r#"<div data-dtoffice-clipboard="{marker}"><pre>{escaped}</pre></div>"#);
        self.write_html(&html, &text)?;
        // macOS wraps HTML, Windows adds a CF_HTML header, etc. Save the
        // exact backend readback (not the original string) for ownership checks.
        let (read_html, read_text) = self.readback()?;
        if !read_html.contains(&marker) || normalize(&read_text) != normalize(&text) {
            return Err("Clipboard hệ thống chưa giữ được dấu nhận dạng DOCX".into());
        }
        self.packet = Some(Packet {
            bytes,
            html: read_html,
            text: normalize(&read_text),
        });
        Ok(())
    }
    pub fn has_package(&self) -> bool {
        self.packet.is_some()
    }
    pub fn clear_package(&mut self) {
        self.packet = None;
    }
    pub fn package_for_paste(&mut self, event_text: &str) -> Option<&[u8]> {
        let Some(p) = self.packet.as_ref() else {
            return None;
        };
        if normalize(event_text) != p.text {
            self.packet = None;
            return None;
        }
        let Ok((html, text)) = self.readback() else {
            self.packet = None;
            return None;
        };
        if !self
            .packet
            .as_ref()
            .is_some_and(|p| p.html == html && p.text == normalize(&text))
        {
            self.packet = None;
            return None;
        }
        self.packet.as_ref().map(|p| p.bytes.as_slice())
    }
    // Explicit toolbar paste uses the same live clipboard ownership check as
    // the keyboard; never imports a stale packet based on an in-app button.
    pub fn current_package(&mut self) -> Option<&[u8]> {
        let text = self.packet.as_ref()?.text.clone();
        self.package_for_paste(&text)
    }
    #[cfg(test)]
    pub fn mock() -> Self {
        Self {
            memory: Some((None, String::new())),
            ..Default::default()
        }
    }
    #[cfg(test)]
    pub fn mock_text(&self) -> String {
        self.memory.as_ref().unwrap().1.clone()
    }
    #[cfg(test)]
    pub fn mock_external_copy(&mut self, text: String) {
        self.memory = Some((None, text));
    }
    #[cfg(test)]
    pub fn mock_external_html(&mut self, html: String, text: String) {
        self.memory = Some((Some(html), text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAM: &[u8] = include_bytes!("../tests/data/exam-synthetic.docx");
    #[test]
    fn same_plain_text_without_marker_does_not_restore_rich_package() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("exam.docx");
        std::fs::write(&src, EXAM).unwrap();
        let doc = Document::open(301, &src).unwrap();
        let mut clip = WholeClipboard::mock();
        clip.copy_document(&doc).unwrap();
        let text = clip.mock_text();
        assert_eq!(clip.package_for_paste(&text).unwrap(), EXAM);
        clip.mock_external_copy(text.clone());
        assert!(clip.package_for_paste(&text).is_none());
        clip.copy_document(&doc).unwrap();
        let marker = clip.memory.as_ref().unwrap().0.clone().unwrap();
        clip.mock_external_html(format!("{marker} unrelated"), text.clone());
        assert!(clip.package_for_paste(&text).is_none());
        clip.copy_document(&doc).unwrap();
        assert!(clip.package_for_paste("unrelated text").is_none());
        assert!(clip.current_package().is_none());
    }
    #[test]
    fn optional_native_html_clipboard_roundtrip_and_invalidation() {
        if std::env::var_os("DT_NATIVE_CLIPBOARD_SMOKE").is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("exam.docx");
        std::fs::write(&src, EXAM).unwrap();
        let doc = Document::open(302, &src).unwrap();
        let mut clip = WholeClipboard::default();
        clip.copy_document(&doc).unwrap();
        let text = clip.packet.as_ref().unwrap().text.clone();
        assert_eq!(clip.package_for_paste(&text).unwrap(), EXAM);
        let mut external = arboard::Clipboard::new().unwrap();
        external.set_text(text.clone()).unwrap();
        assert!(clip.package_for_paste(&text).is_none());
        external.clear().unwrap();
    }
}
