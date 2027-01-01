#!/usr/bin/env python3
"""Verify explicit page-break, paper/margins, shared header/footer and PAGE field."""
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    root=ET.fromstring(z.read("word/document.xml"))
    body=root.find(W+"body")
    p=body.findall(W+"p")
    assert p[0].find(W+"r/"+W+"t").text=="Trang một"
    assert p[1].find(W+"r/"+W+"br").get(W+"type")=="page"
    assert p[2].find(W+"r/"+W+"t").text=="Trang hai"
    sec=body.find(W+"sectPr")
    pg=sec.find(W+"pgSz");assert (pg.get(W+"w"),pg.get(W+"h"),pg.get(W+"orient"))==("11906","8391","landscape")
    mar=sec.find(W+"pgMar")
    assert all(mar.get(W+k)=="1440" for k in ("top","right","bottom","left"))
    assert sec.find(W+"headerReference") is not None and sec.find(W+"footerReference") is not None
    header=ET.fromstring(z.read("word/header1.xml"))
    footer=ET.fromstring(z.read("word/footer1.xml"))
    assert header.find(".//"+W+"t").text=="Đầu trang chung"
    assert footer.find(".//"+W+"t").text=="Chân trang chung"
    assert "PAGE" in footer.find(".//"+W+"fldSimple").get(W+"instr")
print("Pages DOCX check: real page break, A5 landscape, 2.54 cm margins, header/footer and PAGE field")
