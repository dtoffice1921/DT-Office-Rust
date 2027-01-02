"""Independently verify first-page references, PAGE fields and inactive content."""
import sys
from zipfile import ZipFile
from pathlib import Path
from xml.etree import ElementTree as ET
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R="{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
PR="{http://schemas.openxmlformats.org/package/2006/relationships}"
for name,first,first_number in [("first-page.docx",True,True),("first-disabled.docx",False,True),("first-unnumbered.docx",True,False)]:
    with ZipFile(Path(sys.argv[1])/name) as z:
        assert z.testzip() is None
        root=ET.fromstring(z.read("word/document.xml"))
        section=root.find(".//"+W+"sectPr")
        assert (section.find(W+"titlePg") is not None)==first
        assert section.find(W+"pgNumType").get(W+"start")=="3"
        rels={t.get("Id"):t.get("Target") for t in ET.fromstring(z.read("word/_rels/document.xml.rels")).findall(PR+"Relationship")}
        types=ET.fromstring(z.read("[Content_Types].xml"))
        for kind,variant,text,part,num in [
            ("header","default","Đầu thường","header1.xml",None),
            ("header","first","Đầu trang riêng","header2.xml",None),
            ("footer","default","Chân thường","footer1.xml",4 if first else 3),
            ("footer","first","Chân trang riêng","footer2.xml",3 if first_number else None),
        ]:
            ref=next(t for t in section.findall(W+kind+"Reference") if t.get(W+"type")==variant)
            assert rels[ref.get(R+"id")]==part
            assert any(t.get("PartName")=="/word/"+part for t in types)
            body=ET.fromstring(z.read("word/"+part))
            assert body.find(".//"+W+"t").text==text
            if num is not None:
                field=body.find(".//"+W+"fldSimple")
                assert field.get(W+"instr").strip()=="PAGE"
                assert field.find(".//"+W+"t").text==str(num)
            else:
                assert body.find(".//"+W+"fldSimple") is None
        assert root.find(".//"+W+"br").get(W+"type")=="page"
    print("PASS",name,"correct titlePg, distinct refs, start=3, PAGE, dormant content retained")
