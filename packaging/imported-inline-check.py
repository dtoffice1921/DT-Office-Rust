"""Independent lossless ZIP/OOXML check for the synthetic inline-picture edit."""
import sys
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

original = Path("rust/desktop/tests/data/inline-image.docx")
with zipfile.ZipFile(original) as src, zipfile.ZipFile(sys.argv[1]) as dst:
    assert src.testzip() is None and dst.testzip() is None
    assert src.namelist() == dst.namelist() and src.comment == dst.comment
    changed = [name for name in src.namelist() if src.read(name) != dst.read(name)]
    assert changed == ["word/document.xml"], changed
    before, after = (z.read("word/document.xml") for z in (src, dst))
    marker = " ĐÃ SỬA".encode()
    assert after.count(marker) == 1 and after.replace(marker, b"", 1) == before
    ns = {"wp": "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
          "a": "http://schemas.openxmlformats.org/drawingml/2006/main",
          "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships"}
    def geometry(data):
        return [(el.find("wp:extent", ns).attrib, el.find(".//a:blip", ns).attrib)
                for el in ET.fromstring(data).findall(".//wp:inline", ns)]
    assert len(geometry(before)) == 3 and geometry(before) == geometry(after)
    for name in ("word/header1.xml", "word/footer1.xml"):
        assert len(geometry(src.read(name))) == 1
    assert len([n for n in src.namelist() if n.startswith("word/media/")]) == 2
print("Inline images: original geometry, owner relationships, media, header/footer and all unchanged ZIP parts exact.")
