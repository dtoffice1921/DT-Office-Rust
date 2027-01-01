#!/usr/bin/env python3
"""Independent validation of real nested Office Math, not raster or LaTeX."""
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
M="{http://schemas.openxmlformats.org/officeDocument/2006/math}"
with ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    doc=ET.fromstring(z.read("word/document.xml"))
    body=doc.find(W+"body")
    assert body.find(W+"p/"+W+"r/"+W+"t").text=="Công thức thử"
    eq=body.findall(W+"p")[1].find(M+"oMath")
    assert eq is not None
    sub_sup=eq.find(M+"sSubSup")
    assert sub_sup.find(M+"e/"+M+"r/"+M+"t").text=="v"
    assert sub_sup.find(M+"sub/"+M+"r/"+M+"t").text=="0"
    assert sub_sup.find(M+"sup/"+M+"r/"+M+"t").text=="2"
    frac=eq.find(M+"f")
    assert frac.find(M+"num/"+M+"r/"+M+"t").text=="2s"
    rad=frac.find(M+"den/"+M+"rad")
    assert rad.find(M+"radPr/"+M+"degHide").get(M+"val")=="1"
    sup=rad.find(M+"e/"+M+"sSup")
    assert sup.find(M+"e/"+M+"r/"+M+"t").text=="t"
    assert sup.find(M+"sup/"+M+"r/"+M+"t").text=="2"
    assert "Δ E" in "".join(t.text or "" for t in eq.iter(M+"t"))
    assert not any(n.startswith("word/media/") for n in z.namelist())
    assert not list(doc.iter(W+"drawing"))
print("Equation DOCX independent verification: genuine nested OMML fraction, square root, sub/superscript and Greek symbol; no image")
