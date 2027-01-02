"""Check that visual page fragments do not appear as structural DOCX breaks."""
from pathlib import Path
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET

root=Path(sys.argv[1])
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(root/"wrapped.docx") as z:
    assert z.testzip() is None
    doc=ET.fromstring(z.read("word/document.xml"))
    body=doc.find(W+"body")
    paragraphs=body.findall(W+"p")
    assert len(paragraphs)==1
    assert not body.findall(".//"+W+"br")
    assert not paragraphs[0].findall(".//"+W+"sectPr")
    assert len(body.findall(W+"sectPr"))==1
    text="".join(x.text or "" for x in paragraphs[0].iter(W+"t"))
    assert text==(root/"expected.txt").read_text()
    assert "Nội dung trang hai đã sửa" in text
    runs=paragraphs[0].findall(W+"r")
    assert runs[0].find(W+"rPr/"+W+"b") is not None
    assert runs[-1].find(W+"rPr/"+W+"i") is not None
    footer=ET.fromstring(z.read("word/footer1.xml"))
    assert footer.find(".//"+W+"fldSimple") is not None
    assert body.find(W+"sectPr/"+W+"pgNumType").get(W+"start")=="3"
print("Visual fragments: one paragraph, exact Unicode text, rich styles, PAGE intact.")
