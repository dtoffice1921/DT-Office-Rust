#!/usr/bin/env python3
"""Check the format, table, page size and header/footer in a generated DOCX."""
from pathlib import Path
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET
ns = {"w": "http://schemas.openxmlformats.org/wordprocessingml/2006/main"}
w = "{" + ns["w"] + "}"
with ZipFile(Path(sys.argv[1])) as z:
    assert z.testzip() is None
    doc = ET.fromstring(z.read("word/document.xml"))
    head = ET.fromstring(z.read("word/header1.xml"))
    foot = ET.fromstring(z.read("word/footer1.xml"))
    title = doc.find("w:body/w:p", ns)
    assert title.find("w:r/w:t", ns).text == "Tiêu đề thử"
    props = title.find("w:r/w:rPr", ns)
    assert props.find("w:b", ns) is not None
    assert props.find("w:i", ns) is not None
    assert props.find("w:u", ns).get(w+"val") == "single"
    assert props.find("w:rFonts", ns).get(w+"ascii") == "Arial"
    assert props.find("w:sz", ns).get(w+"val") == "36"
    assert props.find("w:color", ns).get(w+"val") == "B91C1C"
    assert title.find("w:pPr/w:jc", ns).get(w+"val") == "center"
    assert title.find("w:pPr/w:spacing", ns).get(w+"line") == "360"
    table=doc.find("w:body/w:tbl",ns); rows=table.findall("w:tr",ns)
    assert len(rows)==2 and all(len(r.findall("w:tc",ns))==3 for r in rows)
    assert rows[0].find("w:tc/w:p/w:r/w:t",ns).text=="Ô bảng"
    sec=doc.find("w:body/w:sectPr",ns)
    assert sec.find("w:pgSz",ns).get(w+"orient")=="landscape"
    assert sec.find("w:pgMar",ns).get(w+"top")=="720"
    assert sec.find("w:headerReference",ns) is not None
    assert sec.find("w:footerReference",ns) is not None
    assert head.find("w:p/w:r/w:t",ns).text=="Đầu trang"
    assert foot.find("w:p/w:r/w:t",ns).text=="Chân trang"
    assert "PAGE" in foot.find(".//w:fldSimple",ns).get(w+"instr")
print("CREATED DOCX independent verification: bold, italic, underline, font, size, color, paragraph spacing/alignment, 2×3 table, landscape, margins, header/footer and PAGE field PASS")
