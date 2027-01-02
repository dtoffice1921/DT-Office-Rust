#!/usr/bin/env python3
"""Independent OOXML check for formatted Unicode selection exported through the editor."""
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET
w = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    root = ET.fromstring(z.read("word/document.xml"))
    p = root.find(f"{w}body/{w}p")
    runs = p.findall(f"{w}r")
    assert [r.find(f"{w}t").text for r in runs] == ["Đầu ", "chữ Ω", " cuối"]
    for i, r in enumerate(runs):
        props = r.find(f"{w}rPr")
        for tag in ("b", "i", "u"):
            assert (props.find(w+tag) is not None) == (i == 1)
        assert props.find(w+"rFonts").get(w+"ascii") == ("Arial" if i == 1 else "Times New Roman")
        assert props.find(w+"sz").get(w+"val") == ("36" if i == 1 else "24")
        assert props.find(w+"color").get(w+"val") == ("B91C1C" if i == 1 else "000000")
print("Rich DOCX check: only the five selected Unicode characters have bold/italic/underline, Arial 18 and red; surrounding text unchanged")
