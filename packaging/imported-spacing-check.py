"""Independent exact byte and semantic checks for paragraph spacing edits."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys

root=Path(sys.argv[1])
NS="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
W="{"+NS+"}"
old=b'<w:spacing w:line="276" w:lineRule="auto"/>'
new=f'<w:spacing w:line="480" w:lineRule="auto" xmlns:dtwsp0="{NS}" dtwsp0:before="120" xmlns:dtwsp1="{NS}" dtwsp1:after="240"/>'.encode()
with ZipFile(root/"source.docx") as before, ZipFile(root/"spaced.docx") as after:
    assert before.namelist()==after.namelist()
    assert before.comment==after.comment
    assert before.testzip() is None and after.testzip() is None
    for name in before.namelist():
        expected=before.read(name)
        if name=="word/document.xml":
            assert old in expected
            expected=expected.replace(old,new,1)
        assert after.read(name)==expected,name
    body=ET.fromstring(after.read("word/document.xml")).find(W+"body")
    p=body.find(W+"p")
    assert p.find(W+"pPr/"+W+"spacing").attrib=={W+"line":"480",W+"lineRule":"auto",W+"before":"120",W+"after":"240"}
    assert "Vật lí thực nghiệm" in p.find(W+"r/"+W+"t").text
    assert body.find(W+"tbl") is not None and body.find(W+"sectPr") is not None
print("Only selected paragraph line, before and after attributes changed; all other ZIP/XML bytes unchanged.")
