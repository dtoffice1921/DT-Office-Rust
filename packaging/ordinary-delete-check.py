"""Independent exact XML/ZIP check of explicitly confirmed row/column deletion."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/ordinary-table.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
for mode in ("row","column"):
    output=Path(sys.argv[1])/f"{mode}-deleted.docx"
    with ZipFile(source) as a, ZipFile(output) as b:
        assert a.namelist()==b.namelist() and a.comment==b.comment
        assert a.testzip() is None and b.testzip() is None
        for name in a.namelist():
            original,edited=a.read(name),b.read(name)
            if name!="word/document.xml":
                assert original==edited,name
                continue
            m=re.search(rb"<w:tbl>.*?</w:tbl>", original, re.S)
            assert m
            table=m[0]
            rows=list(re.finditer(rb"<w:tr(?:\s[^>]*)?>.*?</w:tr>",table,re.S))
            assert len(rows)==2
            if mode=="row":
                expected=table[:rows[0].start()]+table[rows[0].end():]
                texts=[["Quãng đường","m"]]
                widths=[2592,3168]
            else:
                expected=table
                for r in reversed(rows):
                    cell=re.search(rb"<w:tc(?:\s[^>]*)?>.*?</w:tc>",r[0],re.S)
                    assert cell and b'w:w="2592"' in cell[0]
                    start,end=r.start()+cell.start(),r.start()+cell.end()
                    expected=expected[:start]+expected[end:]
                expected=expected.replace(b'<w:gridCol w:w="2592"/>',b'').replace(b'w:w="3168"',b'w:w="5760"')
                texts=[["Đơn vị"],["m"]]
                widths=[5760]
            assert edited==original[:m.start()]+expected+original[m.end():],mode
            root=ET.fromstring(edited)
            t=root.find(w+"body").findall(w+"tbl")[0]
            assert [int(c.get(w+"w")) for c in t.find(w+"tblGrid").findall(w+"gridCol")]==widths
            actual=[]
            for r in t.findall(w+"tr"):
                cells=r.findall(w+"tc")
                assert [int(c.find(w+"tcPr/"+w+"tcW").get(w+"w")) for c in cells]==widths
                actual.append(["".join(k.text or "" for k in c.iter(w+"t")) for c in cells])
            assert actual==texts
    print(f"{mode}: exact intended removal/width compensation; every other XML and ZIP member unchanged.")
