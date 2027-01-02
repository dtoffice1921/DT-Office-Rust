"""Independently verify continuous Word editing changes only intended w:t bytes."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys

root=Path(sys.argv[1])
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(root/"source.docx") as before, ZipFile(root/"edited.docx") as after:
    assert before.namelist()==after.namelist()
    assert before.comment==after.comment
    assert before.testzip() is None and after.testzip() is None
    for name in before.namelist():
        expected=before.read(name)
        if name=="word/document.xml":
            assert expected.count(b">ABCD</w:t>")==1
            assert expected.count(b">EFGH</w:t>")==1
            expected=expected.replace(b">ABCD</w:t>",">ABTiếng Việt 🇻🇳</w:t>".encode()).replace(b">EFGH</w:t>",b">GH</w:t>")
        assert after.read(name)==expected,name
    body=ET.fromstring(after.read("word/document.xml")).find(W+"body")
    runs=body.find(W+"p").findall(W+"r")
    assert len(runs)==3
    assert [r.find(W+"t").text for r in runs]==["ABTiếng Việt 🇻🇳","GH","IJKL"]
    assert runs[0].find(W+"rPr/"+W+"b") is not None
    assert runs[1].find(W+"rPr/"+W+"i") is not None
    assert runs[2].find(W+"rPr/"+W+"u") is not None
    assert body.find(W+"tbl") is not None
    assert body.find(W+"sectPr") is not None
print("Only two intended w:t contents changed; ZIP, run styles, table, and section preserved.")
