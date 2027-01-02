"""Independent check of the synthetic table created through composer controls."""
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET

NS = {"w": "http://schemas.openxmlformats.org/wordprocessingml/2006/main"}
with ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    root = ET.fromstring(z.read("word/document.xml"))
tbl = root.find(".//w:tbl", NS)
rows = tbl.findall("w:tr", NS)
assert len(rows) == 3
assert len(tbl.findall("w:tblGrid/w:gridCol", NS)) == 3
assert [len(r.findall("w:tc", NS)) for r in rows] == [2, 3, 3]
cell = rows[0].find("w:tc", NS)
assert cell.find("w:tcPr/w:gridSpan", NS).get("{"+NS["w"]+"}val") == "2"
p = cell.findall("w:p", NS)
assert ["".join(x.itertext()) for x in [p[0].find(".//w:t",NS),p[1].find(".//w:t",NS)]] == ["Đầu","Cuối"]
assert p[1].find(".//w:b", NS) is not None
print("PASS table gridSpan, row/column grid, both original paragraphs and formatting")
