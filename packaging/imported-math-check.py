"""Verify all original OMML elements and ZIP members survive an adjacent edit."""
import sys
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path
ns={"m":"http://schemas.openxmlformats.org/officeDocument/2006/math"}
with zipfile.ZipFile(Path("rust/desktop/tests/data/imported-math.docx")) as src, zipfile.ZipFile(sys.argv[1]) as dst:
    assert src.testzip() is None and dst.testzip() is None
    assert src.namelist()==dst.namelist() and src.comment==dst.comment
    changed=[n for n in src.namelist() if src.read(n)!=dst.read(n)]
    assert changed==["word/document.xml"],changed
    old,new=(z.read("word/document.xml") for z in (src,dst))
    marker=" ĐÃ SỬA".encode()
    assert new.count(marker)==1 and new.replace(marker,b"",1)==old
    for path,count in [("word/document.xml",5),("word/header1.xml",1),("word/footer1.xml",1)]:
        def objects(z):
            return [ET.tostring(n) for n in ET.fromstring(z.read(path)).findall(".//m:oMath",ns)]
        assert len(objects(src))==count and objects(src)==objects(dst)
print("All 7 OMML equations, including matrix and header/footer, and unrelated ZIP bytes exact.")
