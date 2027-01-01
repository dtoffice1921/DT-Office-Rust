"""Independently check exact split of selected characters into original-style runs."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re,sys

root=Path(sys.argv[1])
NS="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
W="{"+NS+"}"
u=f'<dtw:u xmlns:dtw="{NS}" dtw:val="single"/>'.encode()
with ZipFile(root/"source.docx") as before, ZipFile(root/"partial.docx") as after:
    assert before.namelist()==after.namelist() and before.comment==after.comment
    assert before.testzip() is None and after.testzip() is None
    for name in before.namelist():
        expected=before.read(name)
        if name=="word/document.xml":
            def split(m):
                run=m.group()
                if b">ABCD</w:t>" in run:
                    return run.replace(b">ABCD</w:t>",b">AB</w:t>")+run.replace(b">ABCD</w:t>",b">CD</w:t>").replace(b"</w:rPr>",u+b"</w:rPr>")
                if b">EFGH</w:t>" in run:
                    return run.replace(b">EFGH</w:t>",b">EF</w:t>").replace(b"</w:rPr>",u+b"</w:rPr>")+run.replace(b">EFGH</w:t>",b">GH</w:t>")
                return run
            expected=re.sub(rb"<w:r>.*?</w:r>",split,expected,flags=re.S)
        assert after.read(name)==expected,name
    body=ET.fromstring(after.read("word/document.xml")).find(W+"body")
    runs=body.find(W+"p").findall(W+"r")
    assert [r.find(W+"t").text for r in runs]==["AB","CD","EF","GH","IJKL"]
    assert [r.find(W+"rPr/"+W+"u") is not None for r in runs]==[False,True,True,False,True]
    assert [r.find(W+"rPr/"+W+"b") is not None for r in runs]==[True,True,False,False,False]
    assert [r.find(W+"rPr/"+W+"i") is not None for r in runs]==[False,False,True,True,False]
    assert body.find(W+"tbl") is not None and body.find(W+"sectPr") is not None
print("Only two source runs were split; original text, other styles, table and ZIP members intact.")
