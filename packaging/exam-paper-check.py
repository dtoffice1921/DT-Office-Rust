"""Verify actual paged editor saved DOCX: only two targeted text leaves differ."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys
root=Path(sys.argv[1])
with ZipFile(root/"paper-source.docx") as a,ZipFile(root/"paper-edited.docx") as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment and a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        before,after=a.read(name),b.read(name)
        if name=="word/document.xml":
            expected=before.decode().replace("DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN","DÒNG THÂN BÀI SAU HỘP: TRANG GIẤY").replace("DÒNG Ô BẢNG SAU HỘP","Ô BẢNG ĐÃ SỬA").encode()
            assert after==expected
            ET.fromstring(after)
        else: assert before==after,name
print("Paged editor save: exactly two text changes; all other ZIP parts, page breaks, sections, objects and field XML unchanged.")
