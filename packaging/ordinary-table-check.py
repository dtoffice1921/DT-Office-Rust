"""Verify exact byte changes for the real table toolbar workflow."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/ordinary-table.docx"
output=Path(sys.argv[1])/"table-edited.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(source) as a,ZipFile(output) as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment
    assert a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        original,edited=a.read(name),b.read(name)
        if name!="word/document.xml":
            assert original==edited,name
            continue
        # First table is direct, rectangular and contains no nested table.
        # Construct the exact desired row with no rewriting of other XML.
        match=re.search(rb"<w:tbl>.*?</w:tbl>",original,re.S)
        assert match
        table=match[0]
        row=re.search(rb"<w:tr(?:\s[^>]*)?>.*?</w:tr>",table,re.S)
        assert row
        new=row[0].replace("Đại lượng".encode(),"Thời gian".encode()).replace("Đơn vị".encode(),b"")
        expected=table[:row.end()]+new+table[row.end():]
        expected=expected.replace(b'w:w="2592"',b'w:w="2872"').replace(b'w:w="3168"',b'w:w="2888"')
        assert edited==original[:match.start()]+expected+original[match.end():],"XML changed outside exact requested table patches"
        root=ET.fromstring(edited)
        tables=root.find(w+"body").findall(w+"tbl")
        rows=tables[0].findall(w+"tr")
        assert len(rows)==3
        grid=tables[0].find(w+"tblGrid").findall(w+"gridCol")
        assert [int(c.get(w+"w")) for c in grid]==[2872,2888]
        for r in rows:
            cells=r.findall(w+"tc")
            assert [int(c.find(w+"tcPr/"+w+"tcW").get(w+"w")) for c in cells]==[2872,2888]
        cell0,cell1=rows[1].findall(w+"tc")
        assert [t.text or "" for t in cell0.iter(w+"t")]==["Thời gian"]
        assert [t.text or "" for t in cell1.iter(w+"t")]==[""]
        assert cell0.find(w+"p/"+w+"r/"+w+"rPr/"+w+"b") is not None
        assert cell0.find(w+"tcPr/"+w+"shd").get(w+"fill")=="E9F0F7"
print("Exact XML row insertion, selected text and grid/cell widths; all other ZIP members and nested table unchanged.")
