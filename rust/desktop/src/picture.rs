//! Bounded PNG/JPEG imports. Keep original encoded bytes; decoded pixels are
//! only a small local preview. DOCX relationships are generated at save.
use image::{ImageFormat, ImageReader, Limits};
use quick_xml::escape::escape;
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_MEDIA_BYTES: usize = 24 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub bytes: Arc<Vec<u8>>,
    pub rgba: Arc<Vec<u8>>,
    pub preview_size: [usize; 2],
    pub pixels: (u32, u32),
    pub extension: &'static str,
    pub width_twips: u32,
    pub name: String,
}
impl Picture {
    pub fn read(path: &Path) -> Result<Self, String> {
        let f = File::open(path).map_err(|e| e.to_string())?;
        if !f.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Chỉ chèn được tệp ảnh".into());
        }
        let mut bytes = vec![];
        f.take(MAX_IMAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Self::decode(
            bytes,
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        )
    }
    pub fn decode(bytes: Vec<u8>, name: String) -> Result<Self, String> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err("Ảnh vượt 8 MiB".into());
        }
        let format = image::guess_format(&bytes).map_err(|_| "Ảnh không hợp lệ")?;
        let extension = match format {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            _ => return Err("Chỉ hỗ trợ PNG và JPEG".into()),
        };
        let (w, h) = ImageReader::with_format(Cursor::new(&bytes), format)
            .into_dimensions()
            .map_err(|e| e.to_string())?;
        if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 20_000_000 {
            return Err("Ảnh vượt 8192 px hoặc 20 megapixel".into());
        }
        let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(100 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode().map_err(|e| e.to_string())?;
        let thumb = decoded.thumbnail(768, 768).to_rgba8();
        let preview_size = [thumb.width() as usize, thumb.height() as usize];
        Ok(Self {
            bytes: Arc::new(bytes),
            rgba: Arc::new(thumb.into_raw()),
            preview_size,
            pixels: (w, h),
            extension,
            width_twips: (w * 15).clamp(120, 8640),
            name: name.chars().filter(|c| !c.is_control()).take(120).collect(),
        })
    }
    pub fn mem(&self) -> usize {
        self.bytes.len() + self.rgba.len() + self.name.len() + 128
    }
    pub fn dimensions(&self, max_width: u32, max_height: u32) -> (u32, u32) {
        let (w, h) = self.pixels;
        let width = (u64::from(self.width_twips.min(max_width))
            .min(u64::from(max_height) * u64::from(w) / u64::from(h)))
        .max(1);
        (
            width as u32,
            (width * u64::from(h) / u64::from(w)).max(1) as u32,
        )
    }
    pub fn mime(&self) -> &'static str {
        if self.extension == "png" {
            "image/png"
        } else {
            "image/jpeg"
        }
    }
    pub fn drawing(&self, n: usize, width: u32, height: u32) -> String {
        let (w, h) = self.dimensions(width, height);
        let cx = u64::from(w) * 635;
        let cy = u64::from(h) * 635;
        let name = escape(&self.name);
        // Every drawing is inline (anchored in a paragraph), with original
        // compressed media bytes and independent relationship.
        format!(
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{n}" name="{name}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="{n}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdDTImage{n}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_non_images_and_oversize() {
        assert!(Picture::decode(b"not an image".to_vec(), "x.png".into()).is_err());
        assert!(Picture::decode(vec![0; MAX_IMAGE_BYTES + 1], "x.png".into()).is_err());
    }
}
