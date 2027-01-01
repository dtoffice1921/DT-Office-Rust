"""Check that formatted DOCX modifies only intended direct run properties."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

root=Path(sys.argv[1])
NS="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
W="{"+NS+"}"
def prop(name,value):
    return f'<dtw:{name} xmlns:dtw="{NS}" dtw:val="{value}"/>'.encode()
with ZipFile(root/"source.docx") as before, ZipFile(root/"formatted.docx") as after:
    assert before.namelist()==after.namelist()
    assert before.comment==after.comment
    assert before.testzip() is None and after.testzip() is None
    for name in before.namelist():
        expected=before.read(name)
        if name=="word/document.xml":
            def update(m):
                run=m.group()
                if b">EFGH</w:t>" in run:
                    return run.replace(b"<w:i/>",prop("b","1")+b"<w:i/>")
                if b">IJKL</w:t>" in run:
                    return run.replace(b'<w:color w:val="000000"/>',prop("color","C00000")).replace(b'<w:sz w:val="24"/>',prop("sz","36")).replace(b'<w:u w:val="single"/>',prop("u","none"))
                return run
            expected=re.sub(rb"<w:r>.*?</w:r>", update, expected, flags=re.S)
        assert after.read(name)==expected,name
    body=ET.fromstring(after.read("word/document.xml")).find(W+"body")
    runs=body.find(W+"p").findall(W+"r")
    assert [r.find(W+"t").text for r in runs]==["ABCD","EFGH","IJKL"]
    assert runs[0].find(W+"rPr/"+W+"b") is not None
    assert runs[1].find(W+"rPr/"+W+"b").get(W+"val")=="1"
    assert runs[1].find(W+"rPr/"+W+"i") is not None
    assert runs[2].find(W+"rPr/"+W+"u").get(W+"val")=="none"
    assert runs[2].find(W+"rPr/"+W+"sz").get(W+"val")=="36"
    assert runs[2].find(W+"rPr/"+W+"color").get(W+"val")=="C00000"
    assert body.find(W+"tbl") is not None and body.find(W+"sectPr") is not None
print("Only four intended rPr properties changed; all text and other ZIP bytes intact.")
