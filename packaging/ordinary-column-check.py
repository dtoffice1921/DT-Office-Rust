"""Verify exact XML changes for real imported column toolbar workflow."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/ordinary-table.docx"
output=Path(sys.argv[1])/"column-edited.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(source) as a,ZipFile(output) as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment
    assert a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        original,edited=a.read(name),b.read(name)
        if name!="word/document.xml":
            assert original==edited,name
            continue
        match=re.search(rb"<w:tbl>.*?</w:tbl>",original,re.S)
        assert match
        table=match[0]
        grid=re.search(rb'<w:gridCol w:w="2592"/>',table)
        assert grid
        half=grid[0].replace(b"2592",b"1296")
        expected=table[:grid.start()]+half+half+table[grid.end():]
        # Replace first physical cell in each ordinary row with itself and
        # an identically styled blank clone; expected UI types one new label.
        rows=list(re.finditer(rb"<w:tr(?:\s[^>]*)?>.*?</w:tr>",expected,re.S))
        assert len(rows)==2
        for i,row in reversed(list(enumerate(rows))):
            cell=re.search(rb"<w:tc(?:\s[^>]*)?>.*?</w:tc>",row[0],re.S)
            assert cell
            kept=cell[0].replace(b'w:w="2592"',b'w:w="1296"')
            clone=kept.replace(("Đại lượng" if i==0 else "Quãng đường").encode(),("Thời gian" if i==0 else "").encode())
            start=row.start()+cell.start();end=row.start()+cell.end()
            expected=expected[:start]+kept+clone+expected[end:]
        assert edited==original[:match.start()]+expected+original[match.end():],"unexpected XML outside exact requested column"
        root=ET.fromstring(edited)
        table=root.find(w+"body").findall(w+"tbl")[0]
        grid=table.find(w+"tblGrid").findall(w+"gridCol")
        assert [int(c.get(w+"w")) for c in grid]==[1296,1296,3168]
        rows=table.findall(w+"tr")
        assert len(rows)==2
        for i,row in enumerate(rows):
            cells=row.findall(w+"tc")
            assert [int(c.find(w+"tcPr/"+w+"tcW").get(w+"w")) for c in cells]==[1296,1296,3168]
            plain=lambda cell:"".join(t.text or "" for t in cell.iter(w+"t"))
            assert [plain(c) for c in cells]==[["Đại lượng","Thời gian","Đơn vị"],["Quãng đường","","m"]][i]
            assert cells[1].find(w+"tcPr/"+w+"shd").get(w+"fill")=="E9F0F7"
        assert rows[0].findall(w+"tc")[1].find(w+"p/"+w+"r/"+w+"rPr/"+w+"b") is not None
print("Exact new column, text, split grid/cell widths; remaining XML and every other ZIP member unchanged.")
