"""Verify exact sibling paragraph creation, multiline paste and join; no other ZIP changes."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys,re

root=Path(sys.argv[1])
NS="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
W="{"+NS+"}"
with ZipFile(root/"source.docx") as src, ZipFile(root/"split.docx") as split, ZipFile(root/"pasted.docx") as pasted, ZipFile(root/"joined.docx") as joined:
    assert src.namelist()==split.namelist()==pasted.namelist()==joined.namelist()
    assert src.comment==split.comment==pasted.comment==joined.comment
    assert all(z.testzip() is None for z in (src,split,pasted,joined))
    for name in src.namelist():
        old=src.read(name)
        expected_split=expected_paste=expected_join=old
        if name=="word/document.xml":
            match=re.search(rb"<w:p>.*?</w:p>",old,re.S)
            first=match.group()
            ppr=re.search(rb"<w:pPr>.*?</w:pPr>",first,re.S).group()
            a,b,c=re.findall(rb"<w:r>.*?</w:r>",first,re.S)
            assert b">ABCD</w:t>" in a and b">EFGH</w:t>" in b and b">IJKL</w:t>" in c
            def para(*runs):return b"<w:p>"+ppr+b"".join(runs)+b"</w:p>"
            left=para(a,b.replace(b">EFGH</w:t>",b">EF</w:t>"))
            gh=b.replace(b">EFGH</w:t>",b">GH</w:t>")
            right=para(gh,c)
            expected_split=old[:match.start()]+left+right+old[match.end():]
            middle=para(gh.replace(b">GH</w:t>",">Tiếng Việt</w:t>".encode()))
            last=para(gh.replace(b">GH</w:t>",">Mới</w:t>".encode()),gh,c)
            expected_paste=old[:match.start()]+left+middle+last+old[match.end():]
            expected_join=old[:match.start()]+para(a,b.replace(b">EFGH</w:t>",b">EF</w:t>"),gh.replace(b">GH</w:t>",">Tiếng Việt</w:t>".encode()),gh.replace(b">GH</w:t>",">Mới</w:t>".encode()),gh,c)+old[match.end():]
        assert split.read(name)==expected_split,name
        assert pasted.read(name)==expected_paste,name
        assert joined.read(name)==expected_join,name
    body=ET.fromstring(pasted.read("word/document.xml")).find(W+"body")
    paras=body.findall(W+"p")
    assert ["".join(t.text or "" for t in p.iter(W+"t")) for p in paras]==["ABCDEF","Tiếng Việt","MớiGHIJKL"]
    runs=[r for p in paras for r in p.findall(W+"r")]
    assert [r.find(W+"t").text for r in runs]==["ABCD","EF","Tiếng Việt","Mới","GH","IJKL"]
    assert [r.find(W+"rPr/"+W+"b") is not None for r in runs]==[True,False,False,False,False,False]
    assert [r.find(W+"rPr/"+W+"i") is not None for r in runs]==[False,True,True,True,True,False]
    assert [r.find(W+"rPr/"+W+"u") is not None for r in runs]==[False,False,False,False,False,True]
    assert body.find(W+"tbl") is not None and body.find(W+"sectPr") is not None
    merged=ET.fromstring(joined.read("word/document.xml")).find(W+"body").findall(W+"p")
    assert len(merged)==1
    assert ["".join(t.text or "" for t in p.iter(W+"t")) for p in merged]==["ABCDEFTiếng ViệtMớiGHIJKL"]
print("Enter, multiline paste and join produced real sibling paragraphs; all other ZIP/XML bytes intact.")
