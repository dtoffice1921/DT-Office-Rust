"""Independent check for real rectangular table merges."""
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    root=ET.fromstring(z.read("word/document.xml"))
tbl=root.find(".//"+W+"tbl")
rows=tbl.findall(W+"tr")
assert len(rows)==3 and len(tbl.findall(W+"tblGrid/"+W+"gridCol"))==3
cells=[r.findall(W+"tc") for r in rows]
assert list(map(len,cells))==[2,2,3]
anchor, continuation=cells[0][0],cells[1][0]
for cell in [anchor,continuation]:
    assert cell.find(W+"tcPr/"+W+"gridSpan").get(W+"val")=="2"
assert anchor.find(W+"tcPr/"+W+"vMerge").get(W+"val")=="restart"
assert continuation.find(W+"tcPr/"+W+"vMerge") is not None
assert not continuation.findall(".//"+W+"t")
paras=anchor.findall(W+"p")
assert ["".join(t.text or "" for t in p.iter(W+"t")) for p in paras]==["A1","B1","A2","B2"]
assert paras[-1].find(".//"+W+"b") is not None and paras[-1].find(".//"+W+"i") is not None
assert sorted(t.text for t in tbl.iter(W+"t"))==sorted(["A1","B1","C1","A2","B2","C2","A3","B3","C3"])
print("PASS rectangular gridSpan+vMerge, all 9 original texts exactly once, B2 formatting")
