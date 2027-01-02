#!/usr/bin/env python3
"""Independent check of inline drawings, relationships, media, size and aspect."""
import sys
from zipfile import ZipFile
from pathlib import Path
from xml.etree import ElementTree as ET
folder=Path(sys.argv[1])
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
WP="{http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing}"
R="{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
A="{http://schemas.openxmlformats.org/drawingml/2006/main}"
P="{http://schemas.openxmlformats.org/package/2006/relationships}"
C="{http://schemas.openxmlformats.org/package/2006/content-types}"
with ZipFile(folder/"picture.docx") as z:
    assert z.testzip() is None
    root=ET.fromstring(z.read("word/document.xml"))
    rel=ET.fromstring(z.read("word/_rels/document.xml.rels"))
    types=ET.fromstring(z.read("[Content_Types].xml"))
    drawings=list(root.iter(WP+"inline"))
    assert len(drawings)==2
    for n,inline,ext,mime,dim in [(2,drawings[0],"png","image/png",(1828800,914400)),(3,drawings[1],"jpg","image/jpeg",(914400,457200))]:
        extent=inline.find(WP+"extent")
        assert (int(extent.get("cx")),int(extent.get("cy")))==dim
        blip=next(inline.iter(A+"blip"))
        rid=blip.get(R+"embed")
        link=next(e for e in rel.findall(P+"Relationship") if e.get("Id")==rid)
        name="word/"+link.get("Target")
        assert name==f"word/media/dtimage{n}.{ext}"
        assert z.read(name)==(folder/f"synthetic.{ext}").read_bytes()
        assert next(e for e in types.findall(C+"Override") if e.get("PartName")=="/"+name).get("ContentType")==mime
print("Picture DOCX check: original PNG/JPEG bytes, correct relationships, inline drawings, sizes and 2:1 aspect ratio")
