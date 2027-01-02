"""Independently assert exact preservation of the synthetic exam package."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys

root=Path(sys.argv[1])
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
MC="{http://schemas.openxmlformats.org/markup-compatibility/2006}"
M="{http://schemas.openxmlformats.org/officeDocument/2006/math}"
R="{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
PKG="{http://schemas.openxmlformats.org/package/2006/relationships}"
BODY="DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN"
BODY_NEW="DÒNG THÂN BÀI SAU HỘP: ĐÃ CHỈNH SỬA"
HDR="PHẦN B – ĐẦU TRANG ĐẦU RIÊNG"
HDR_NEW="PHẦN B – ĐẦU TRANG ĐẦU ĐÃ SỬA"
MAIN="word/document.xml"
assert (root/"exam-undo.docx").read_bytes()==(root/"exam-source.docx").read_bytes()
with ZipFile(root/"exam-source.docx") as a, ZipFile(root/"exam-edited.docx") as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment and a.testzip() is None and b.testzip() is None
    before=ET.fromstring(a.read(MAIN)).find(W+"body")
    after=ET.fromstring(b.read(MAIN)).find(W+"body")
    assert len(before.findall(W+"tbl"))==len(after.findall(W+"tbl"))==1
    assert len(after.findall(".//"+W+"tbl"))==3 # main + two alternate box representations
    assert after.find(".//"+W+"gridSpan").attrib[W+"val"]=="3"
    boxes=after.findall(".//"+W+"txbxContent")
    assert len(boxes)==2
    for box in boxes:
        assert BODY_NEW not in "".join(t.text or "" for t in box.findall(".//"+W+"t"))
        assert box.find(W+"tbl") is not None
    def text(p):return "".join(t.text or "" for t in p.findall(".//"+W+"t"))
    assert sum(text(p)==BODY_NEW for p in after.findall(W+"p"))==1
    assert after.find(".//"+MC+"Choice") is not None and after.find(".//"+MC+"Fallback") is not None
    assert after.find(".//"+M+"oMath/"+M+"f") is not None
    sect=after.find(W+"sectPr")
    assert sect.find(W+"titlePg") is not None and sect.find(W+"pgNumType").attrib[W+"start"]=="1"
    assert len(after.findall(".//"+W+"sectPr"))==2
    rid=next(h.attrib[R+"id"] for h in sect.findall(W+"headerReference") if h.attrib[W+"type"]=="first")
    rel=ET.fromstring(a.read("word/_rels/document.xml.rels"))
    tgt=next(x.attrib["Target"] for x in rel.findall(PKG+"Relationship") if x.attrib["Id"]==rid)
    header=tgt[1:] if tgt.startswith("/") else "word/"+tgt
    assert HDR_NEW in text(ET.fromstring(b.read(header)))
    assert any(b"PAGE" in b.read(n) for n in a.namelist() if n.startswith("word/footer") and n.endswith(".xml"))
    for n in a.namelist():
        x=a.read(n);y=b.read(n)
        if n==MAIN: assert y==x.replace(BODY.encode(),BODY_NEW.encode())
        elif n==header: assert y==x.replace(HDR.encode(),HDR_NEW.encode())
        else: assert x==y,n
with ZipFile(root/"exam-malformed.docx") as bad:
    try: ET.fromstring(bad.read(MAIN))
    except ET.ParseError: pass
    else: raise AssertionError("Malformed twin unexpectedly parses")
print("Synthetic exam: exact unmodified ZIP entries; main table, two textbox variants, OMML, section and page fields preserved; body/header edits exact; malformed XML rejected; undo byte-identical.")
