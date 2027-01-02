"""Independent exact byte and semantic checks of run font and paragraph alignment."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re, sys

root=Path(sys.argv[1])
NS="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
W="{"+NS+"}"
font=b'<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:eastAsia="Times New Roman" w:cs="Times New Roman"/>'
arial=f'<dtw:rFonts xmlns:dtw="{NS}" dtw:ascii="Arial" dtw:hAnsi="Arial" dtw:eastAsia="Arial" dtw:cs="Arial"/>'.encode()
left=b'<w:jc w:val="left"/>'
center=f'<dtw:jc xmlns:dtw="{NS}" dtw:val="center"/>'.encode()
with ZipFile(root/"source.docx") as before, ZipFile(root/"font.docx") as after, ZipFile(root/"aligned.docx") as aligned:
    assert before.namelist()==after.namelist()==aligned.namelist()
    assert before.comment==after.comment==aligned.comment
    assert before.testzip() is None and after.testzip() is None and aligned.testzip() is None
    for name in before.namelist():
        expected=before.read(name)
        if name=="word/document.xml":
            def split(m):
                run=m.group()
                if b">ABCD</w:t>" in run:
                    return run.replace(b">ABCD</w:t>",b">AB</w:t>")+run.replace(b">ABCD</w:t>",b">CD</w:t>").replace(font,arial)
                if b">EFGH</w:t>" in run:
                    return run.replace(b">EFGH</w:t>",b">EF</w:t>").replace(font,arial)+run.replace(b">EFGH</w:t>",b">GH</w:t>")
                return run
            expected=re.sub(rb"<w:r>.*?</w:r>",split,expected,flags=re.S)
        assert after.read(name)==expected,name
        assert aligned.read(name)==(expected.replace(left,center,1) if name=="word/document.xml" else expected),name
    body=ET.fromstring(aligned.read("word/document.xml")).find(W+"body")
    p=body.find(W+"p")
    assert p.find(W+"pPr/"+W+"jc").get(W+"val")=="center"
    runs=p.findall(W+"r")
    assert [r.find(W+"t").text for r in runs]==["AB","CD","EF","GH","IJKL"]
    for run, face in zip(runs, ["Times New Roman","Arial","Arial","Times New Roman","Times New Roman"]):
        assert run.find(W+"rPr/"+W+"rFonts").attrib=={W+k:face for k in ["ascii","hAnsi","eastAsia","cs"]}
    assert [r.find(W+"rPr/"+W+"b") is not None for r in runs]==[True,True,False,False,False]
    assert [r.find(W+"rPr/"+W+"i") is not None for r in runs]==[False,False,True,True,False]
    assert [r.find(W+"rPr/"+W+"u") is not None for r in runs]==[False,False,False,False,True]
    assert body.find(W+"tbl") is not None and body.find(W+"sectPr") is not None
print("Font applied only to CD/EF, paragraph centered; all other bytes unchanged.")
