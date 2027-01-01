"""Verify real imported Word line break insert/remove with exact unrelated ZIP parts."""
from pathlib import Path
from zipfile import ZipFile
import re,sys
from xml.etree import ElementTree as ET
root=Path(sys.argv[1])
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(root/"source.docx") as source,ZipFile(root/"soft.docx") as soft,ZipFile(root/"joined.docx") as joined:
    assert source.namelist()==soft.namelist()==joined.namelist()
    assert source.comment==soft.comment==joined.comment
    assert all(z.testzip() is None for z in [source,soft,joined])
    for name in source.namelist():
        old=source.read(name)
        x=y=old
        if name=="word/document.xml":
            p=re.search(rb"<w:p>.*?</w:p>",old,re.S)
            runs=re.findall(rb"<w:r>.*?</w:r>",p.group(),re.S)
            a,b,c=runs
            assert b">EFGH</w:t>" in b
            left=b.replace(b">EFGH</w:t>",b">EF</w:t>")
            right=b.replace(b">EFGH</w:t>",b">!GH</w:t>")
            br=re.sub(rb'<w:t[^>]*>EFGH</w:t>',b'<dtwbr:br xmlns:dtwbr="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>',b)
            x=old.replace(b,left+br+right,1)
            y=old.replace(b,left+right,1)
        assert soft.read(name)==x,name
        assert joined.read(name)==y,name
    for z,expected,count in [(soft,"ABCDEF\n!GHIJKL",1),(joined,"ABCDEF!GHIJKL",0)]:
        body=ET.fromstring(z.read("word/document.xml")).find(W+"body")
        p=body.findall(W+"p")
        assert len(p)==1
        text="".join((e.text or "") if e.tag==W+"t" else "\n" if e.tag==W+"br" else "" for e in p[0].iter())
        assert text==expected
        assert len(p[0].findall(".//"+W+"br"))==count
print("True line-break insert/delete, editable text, exact surrounding XML and all other ZIP parts.")
