#!/usr/bin/env python3
"""Synthetic OOXML fixture and independent ZIP/tree verification; no user files."""
import argparse
import base64
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile, ZIP_DEFLATED

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
M = "http://schemas.openxmlformats.org/officeDocument/2006/math"
XML_SPACE = "{http://www.w3.org/XML/1998/namespace}space"
TEXT = "{" + W + "}t"
HEADER = f'<w:hdr xmlns:w="{W}"><w:p><w:r><w:t>TRƯỜNG THPT – Đầu trang</w:t></w:r></w:p></w:hdr>'
FOOTER = f'''<w:ftr xmlns:w="{W}"><w:p><w:r><w:t>Vật lí – Chân trang</w:t></w:r></w:p>
<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>'''
PICTURE = '''<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">
<wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Ảnh thử"/>
<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
<pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="test.png"/><pic:cNvPicPr/></pic:nvPicPr>
<pic:blipFill><a:blip r:embed="rImg"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>'''
DOC = f'''<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:m="{M}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>
<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>ĐỀ KIỂM TRA</w:t></w:r><w:r><w:t xml:space="preserve"> Vật lí 12</w:t></w:r></w:p>
<w:p><w:r><w:t>Nhiệt độ, nhiệt lượng và công thức</w:t></w:r></w:p>
<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Ô gộp ngang</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>Bảng thực nghiệm</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Ô có bảng lồng</w:t></w:r></w:p>
<w:tbl><w:tblPr><w:tblW w:w="2000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Ô lồng</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>Công thức cần giữ: </w:t></w:r><m:oMath><m:r><m:t>Q=mcΔt</m:t></m:r></m:oMath></w:p>
{PICTURE}
<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rH"/><w:footerReference w:type="default" r:id="rF"/><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:pPr><w:r><w:t>Cuối phần một</w:t></w:r></w:p>
<w:p><w:r><w:t>Phần hai</w:t></w:r></w:p>
<w:sectPr><w:headerReference w:type="default" r:id="rH"/><w:footerReference w:type="default" r:id="rF"/><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
</w:body></w:document>'''
PNGBYTES = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=")

def create(path):
    template = Path(__file__).resolve().parent.parent / "rust/desktop/assets/blank.docx"
    with ZipFile(template) as original:
        parts = {name: original.read(name) for name in original.namelist()}
    rel = parts["word/_rels/document.xml.rels"].decode()
    types = parts["[Content_Types].xml"].decode()
    for rid, kind, target in [("rH", "header", "header1.xml"), ("rF", "footer", "footer1.xml"), ("rImg", "image", "media/test.png")]:
        rel = rel.replace("</Relationships>", f'<Relationship Id="{rid}" Type="{R}/{kind}" Target="{target}"/></Relationships>')
    types = types.replace("</Types>", '<Default Extension="png" ContentType="image/png"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/></Types>')
    parts.update({
        "word/document.xml": DOC.encode(),
        "word/header1.xml": HEADER.encode(),
        "word/footer1.xml": FOOTER.encode(),
        "word/media/test.png": PNGBYTES,
        "word/_rels/document.xml.rels": rel.encode(),
        "[Content_Types].xml": types.encode(),
    })
    with ZipFile(path, "w", ZIP_DEFLATED) as target:
        for name, content in parts.items():
            target.writestr(name, content)

def verify(source, output):
    """Every member must match exactly except edited Word text nodes."""
    edits = 0
    changed_parts = set()
    with ZipFile(source) as a, ZipFile(output) as b:
        assert a.testzip() is None and b.testzip() is None
        assert a.namelist() == b.namelist(), "package member names/order changed"
        for name in a.namelist():
            before, after = a.read(name), b.read(name)
            if before == after:
                continue
            assert name.startswith("word/") and (
                name == "word/document.xml" or "/header" in name or "/footer" in name
            ), f"unexpected package modification: {name}"
            changed_parts.add(name)
            left, right = ET.fromstring(before), ET.fromstring(after)
            ls, rs = list(left.iter()), list(right.iter())
            assert len(ls) == len(rs), f"XML node count changed: {name}"
            for old, new in zip(ls, rs):
                assert old.tag == new.tag
                assert len(old) == len(new)
                assert old.tail == new.tail
                if old.tag == TEXT and new.text != old.text:
                    assert new.text == (old.text or "") + " [DT]", (name, old.text, new.text)
                    # Only text or a necessary xml:space preservation flag may change.
                    attrs = dict(new.attrib)
                    if attrs.get(XML_SPACE) == "preserve" and XML_SPACE not in old.attrib:
                        del attrs[XML_SPACE]
                    assert attrs == old.attrib
                    edits += 1
                else:
                    assert new.text == old.text
                    assert new.attrib == old.attrib
    assert edits >= 3 and len(changed_parts) >= 3, (edits, changed_parts)
    print(f"DOCX independent verification: {edits} edited text nodes, {len(changed_parts)} changed XML parts; all other members and nodes identical")

if __name__ == "__main__":
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="mode", required=True)
    c = sub.add_parser("create"); c.add_argument("file", type=Path)
    v = sub.add_parser("verify"); v.add_argument("source", type=Path); v.add_argument("output", type=Path)
    args = p.parse_args()
    if args.mode == "create": create(args.file)
    else: verify(args.source, args.output)
