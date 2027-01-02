"""Verify a typed edit in a page fragment without inserting page breaks."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys,re
source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/measured-word.docx"
out=Path(sys.argv[1])/"measured-edited.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
marker=" [SỬA]".encode()
with ZipFile(source) as a,ZipFile(out) as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment
    assert a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        x,y=a.read(name),b.read(name)
        if name!="word/document.xml":
            assert x==y,name
            continue
        assert y.count(marker)==1
        assert y.replace(marker,b"",1)==x
        old,new=ET.fromstring(x),ET.fromstring(y)
        paragraphs=new.find(w+"body").findall(w+"p")
        before=old.find(w+"body").findall(w+"p")
        assert len(paragraphs)==len(before)
        text="".join(t.text or "" for t in paragraphs[0].iter(w+"t"))
        assert re.findall(r"\bM\d\d\b",text)==[f"M{i:02}" for i in range(1,73)]
        assert re.search(r"M\d\d \[SỬA\]",text)
        assert sum(1 for _ in new.iter(w+"br"))==sum(1 for _ in old.iter(w+"br"))
    print("Measured fragment edit: exactly one text insertion; all 72 labels, section/HF/style/other ZIP members unchanged, no generated page break.")
