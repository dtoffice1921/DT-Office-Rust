"""Independent ZIP check of the actual whole-DOCX clipboard UI roundtrip."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys
p=Path(sys.argv[1])
assert (p/"clipboard-pasted.docx").read_bytes()==(p/"clipboard-snapshot.docx").read_bytes()
body="DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN".encode()
new_body="DÒNG THÂN BÀI SAU HỘP: COPY TOÀN BỘ".encode()
header="PHẦN B – ĐẦU TRANG ĐẦU RIÊNG".encode()
new_header="PHẦN B – HEADER COPY TOÀN BỘ".encode()
changed=[]
with ZipFile(p/"clipboard-source.docx") as a,ZipFile(p/"clipboard-pasted.docx") as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment and a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        before,after=a.read(name),b.read(name)
        if before!=after:
            changed.append(name)
            assert after==before.replace(body,new_body).replace(header,new_header)
            ET.fromstring(after)
    assert len(changed)==2 and "word/document.xml" in changed and any(n.startswith("word/header") for n in changed)
print("Whole DOCX clipboard paste byte-identical to immutable copy snapshot; original ZIP only two intentional text edits. Styles, equations, tables, objects, sections and headers retained.")
