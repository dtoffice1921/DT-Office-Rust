"""Verify that displaying inherited styles and toggling bold writes only the direct override."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys
source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/inherited-style.docx"
edited=Path(sys.argv[1])/"style-edited.docx"
W="http://schemas.openxmlformats.org/wordprocessingml/2006/main";w="{"+W+"}"
addition=f'<dtw:rPr xmlns:dtw="{W}"><dtw:b xmlns:dtw="{W}" dtw:val="0"/></dtw:rPr>'.encode()
with ZipFile(source) as a,ZipFile(edited) as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment
    assert a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        old,new=a.read(name),b.read(name)
        if name!="word/document.xml":
            assert old==new,name
            continue
        assert new.count(addition)==1
        assert new.replace(addition,b"",1)==old
        root=ET.fromstring(new)
        p=root.find(w+"body").find(w+"p")
        assert p.find(w+"pPr/"+w+"pStyle").get(w+"val")=="DTDerived"
        runs=p.findall(w+"r")
        assert runs[0].find(w+"rPr/"+w+"b").get(w+"val")=="0"
        assert runs[1].find(w+"rPr/"+w+"rStyle").get(w+"val")=="DTCharDerived"
        assert "".join(t.text or "" for t in p.iter(w+"t"))=="KẾ THỪA XANH. STYLE KÝ TỰ. TRỰC TIẾP TẮT."
    print("Inherited style remains in styles.xml, theme and all original parts; exact direct bold-off only in selected run.")
