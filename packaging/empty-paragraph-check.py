"""Verify explicit blank paragraph and blank cell activation without rewriting."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/empty-paragraphs.docx"
output=Path(sys.argv[1])/"empty-edited.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(source) as a,ZipFile(output) as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment
    assert a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        original,edited=a.read(name),b.read(name)
        if name!="word/document.xml":
            assert original==edited,name
            continue
        expected=original
        for ident,text in [(b"12345678","Dòng mới"),(b"ABCDEF12","Ô mới")]:
            raw=b'<w:p w14:paraId="'+ident+b'"/>'
            assert expected.count(raw)==1
            replacement=raw[:-2]+b'><w:r><w:t xml:space="preserve">'+text.encode()+b'</w:t></w:r></w:p>'
            expected=expected.replace(raw,replacement)
        assert edited==expected,"unexpected XML change outside two requested empty paragraphs"
        root=ET.fromstring(edited)
        body=root.find(w+"body")
        plain=lambda p:"".join(t.text or "" for t in p.iter(w+"t"))
        assert plain(body.findall(w+"p")[1])=="Dòng mới"
        table=body.findall(w+"tbl")[0]
        assert plain(table.findall(w+"tr")[0].findall(w+"tc")[0])=="Ô mới"
print("Exact two empty paragraphs activated and typed; IDs and all other XML/ZIP members unchanged.")
