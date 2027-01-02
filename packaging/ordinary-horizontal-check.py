"""Independent exact XML/ZIP validation of horizontal merge/split in an imported table."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re,sys

source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/ordinary-table.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
for mode in ("merged","split"):
    out=Path(sys.argv[1])/f"horizontal-{mode}.docx"
    with ZipFile(source) as a,ZipFile(out) as b:
        assert a.namelist()==b.namelist() and a.comment==b.comment
        assert a.testzip() is None and b.testzip() is None
        for name in a.namelist():
            original,edited=a.read(name),b.read(name)
            if name!="word/document.xml":
                assert original==edited,name
                continue
            match=re.search(rb"<w:tbl>.*?</w:tbl>",original,re.S)
            table=match[0]
            row=re.search(rb"<w:tr>.*?</w:tr>",table,re.S)
            cells=re.findall(rb"<w:tc>.*?</w:tc>",row[0],re.S)
            assert len(cells)==2
            left,right=cells
            lp=re.search(rb"<w:p>.*?</w:p>",left,re.S)[0]
            rp=re.search(rb"<w:p>.*?</w:p>",right,re.S)[0]
            assert "Đại lượng".encode() in lp and "Đơn vị".encode() in rp
            if mode=="merged":
                expected=left.replace(b'w:w="2592"/>',b'w:w="5760"/><w:gridSpan w:val="2"/>').replace(b"</w:tc>",rp+b"</w:tc>")
                widths=[5760]; texts=[["Đại lượng","Đơn vị"]]
            else:
                first=left.replace(b"</w:tc>",rp+b"</w:tc>")
                blank=left.replace(b'w:w="2592"',b'w:w="3168"').replace("Đại lượng".encode(),b"")
                expected=first+blank
                widths=[2592,3168];texts=[["Đại lượng","Đơn vị"],[""]]
            new_row=b"<w:tr>"+expected+b"</w:tr>"
            new_table=table[:row.start()]+new_row+table[row.end():]
            assert edited==original[:match.start()]+new_table+original[match.end():],mode
            root=ET.fromstring(edited)
            t=root.find(w+"body").findall(w+"tbl")[0]
            assert [int(c.get(w+"w")) for c in t.find(w+"tblGrid").findall(w+"gridCol")]==[2592,3168]
            row=t.findall(w+"tr")[0]
            cells=row.findall(w+"tc")
            assert [int(c.find(w+"tcPr/"+w+"tcW").get(w+"w")) for c in cells]==widths
            assert [["".join(k.text or "" for k in p.iter(w+"t")) for p in c.findall(w+"p")] for c in cells]==texts
    print(f"{mode}: both original paragraphs preserved, exact cell/gridSpan/width changes only, all other ZIP members unchanged.")
